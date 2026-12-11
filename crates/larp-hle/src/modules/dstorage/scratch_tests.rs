// Synthetic input only. No title files, caches, settings or GPU are needed.
// Included in queue_tests so these checks exercise the production request path.

// Apply the application's allocator to the HLE test binary too. The buffer
// replay must not attribute Windows system-heap behavior to a mimalloc app.
#[global_allocator]
static SCRATCH_TEST_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// RFC 1950/1951 stored blocks: a valid zlib stream with known payload, including
/// its Adler-32. This deliberately measures buffer handling without making a
/// claim about the compression ratio of title data.
fn stored_zlib(bytes: &[u8]) -> Vec<u8> {
    let mut stream = vec![0x78, 0x01];
    let mut remaining = bytes;
    loop {
        let n = remaining.len().min(u16::MAX as usize);
        stream.push(u8::from(n == remaining.len()));
        stream.extend_from_slice(&(n as u16).to_le_bytes());
        stream.extend_from_slice(&(!(n as u16)).to_le_bytes());
        stream.extend_from_slice(&remaining[..n]);
        remaining = &remaining[n..];
        if remaining.is_empty() {
            break;
        }
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    stream.extend_from_slice(&((b << 16) | a).to_be_bytes());
    stream
}

struct ScratchFile {
    path: std::path::PathBuf,
    file: *mut Instance<File>,
}

impl ScratchFile {
    fn new(bytes: &[u8]) -> Self {
        use std::io::Write;
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "larp-dstorage-scratch-{}-{}.data",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        file.write_all(bytes).unwrap();
        let file = Instance::create(
            Object::new("dstorage test file", &FILE_VTABLE),
            File { file, id: None },
        )
        .cast();
        Self { path, file }
    }

    fn request(&self, len: usize, options: u64) -> Request {
        Request {
            source: self.file.cast(),
            ..test_req(len as u32, options)
        }
    }
}

impl Drop for ScratchFile {
    fn drop(&mut self) {
        release(self.file);
        std::fs::remove_file(&self.path).unwrap();
    }
}

#[test]
fn scratch_file_reads_recover_from_eof_without_exposing_a_previous_tail() {
    let _guard = SCRATCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::thread::spawn(|| {
        let file = ScratchFile::new(&[0x11, 0x22, 0x33, 0x44]);
        let mut request = file.request(4, 0);
        let first = read_source(&request).unwrap();
        assert_eq!(&*first, &[0x11, 0x22, 0x33, 0x44]);
        let pointer = first.as_ptr();
        drop(first);
        request.offset = 2;
        assert!(matches!(read_source(&request), Err(END_OF_FILE)));
        request.source_size = 2;
        let next = read_source(&request).unwrap();
        assert_eq!(next.as_ptr(), pointer);
        assert_eq!(&*next, &[0x33, 0x44]);
        // Plain-file execute must fail before copying the partially read bounce
        // buffer to a destination, even when that buffer contains old bytes.
        drop(next);
        let mut destination = [0xA5; 4];
        request.source_size = 4;
        request.destination = destination.as_mut_ptr().cast();
        assert!(matches!(
            execute(&request, Some(&Destination::Title)),
            Err(END_OF_FILE)
        ));
        assert_eq!(destination, [0xA5; 4]);
    })
    .join()
    .unwrap();
}

#[test]
fn scratch_two_stage_inflate_exposes_only_written_bytes_and_recovers_from_corruption() {
    let _guard = SCRATCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::thread::spawn(|| {
        let payload = b"synthetic packed input";
        let stream = stored_zlib(payload);
        let file = ScratchFile::new(&stream);
        let request = Request {
            intermediate_size: 4096,
            ..file.request(stream.len(), ZLIB | 2)
        };
        // Seed a longer initialized tail that inflate must never expose.
        ScratchBuf::take(ScratchSlot::Intermediate, 4096)
            .as_mut_slice()
            .fill(0xCC);
        let first = unpacked_source(&request, 1).unwrap();
        assert_eq!(&*first, payload);
        let pointer = first.as_ptr();
        drop(first);
        // A truncated input fails and both slots remain reusable.
        assert!(matches!(
            unpacked_source(
                &Request {
                    source_size: 4,
                    ..request
                },
                1
            ),
            Err(INVALID_DATA)
        ));
        let next = unpacked_source(&request, 1).unwrap();
        assert_eq!(next.as_ptr(), pointer);
        assert_eq!(&*next, payload);
        drop(next);
        let src = ScratchBuf::take(ScratchSlot::Source, stream.len());
        let mid = ScratchBuf::take(ScratchSlot::Intermediate, 4096);
        assert_ne!(src.as_ptr(), mid.as_ptr());
        // Zlib-only file and memory paths keep their original output.
        let source = read_source(&request).unwrap();
        let mut output = vec![0xCC; payload.len() + 64];
        let n = unpack(&request, 0, None, &source, &mut output).unwrap();
        assert_eq!(&output[..n], payload);
        assert!(output[n..].iter().all(|&byte| byte == 0xCC));
        let memory = Request {
            options: MEMORY_SOURCE | ZLIB,
            source: stream.as_ptr().cast(),
            ..request
        };
        let borrowed = read_source(&memory).unwrap();
        assert!(matches!(borrowed, SourceBytes::Borrowed(_)));
        assert_eq!(borrowed.as_ptr(), stream.as_ptr());
    })
    .join()
    .unwrap();
}

#[test]
fn scratch_nested_checkout_and_failed_budget_admission_preserve_accounting() {
    let _guard = SCRATCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::thread::spawn(|| {
        let mut outer = ScratchBuf::take(ScratchSlot::Source, 32 << 10);
        outer.as_mut_slice().fill(0x37);
        let outer_at = outer.as_ptr();
        let inner = ScratchBuf::take(ScratchSlot::Source, 64 << 10);
        assert_ne!(outer_at, inner.as_ptr());
        drop(inner);
        drop(outer);
        let retained = WORKER_SCRATCH.with_borrow(|scratch| scratch.source.capacity());
        assert_eq!(retained, 64 << 10);
        assert_eq!(RETAINED_BYTES.load(Ordering::Relaxed), retained);
        // The same checked CAS used on Drop rejects concurrent overcommit and
        // integer overflow without changing the accepted total.
        let bytes = AtomicUsize::new(0);
        let gate = std::sync::Barrier::new(32);
        std::thread::scope(|scope| {
            for _ in 0..32 {
                let (bytes, gate) = (&bytes, &gate);
                scope.spawn(move || {
                    gate.wait();
                    try_reserve_in(bytes, 3, 32);
                });
            }
        });
        assert_eq!(bytes.load(Ordering::Relaxed), 30);
        assert!(!try_reserve_in(&bytes, usize::MAX, usize::MAX));
        assert_eq!(bytes.load(Ordering::Relaxed), 30);
    })
    .join()
    .unwrap();
    assert_eq!(RETAINED_BYTES.load(Ordering::Relaxed), 0);
}

#[test]
fn scratch_requests_progress_with_a_full_retention_budget() {
    // Release the retaining threads even if an assertion or read panics.
    struct Finish<'a>(&'a std::sync::Barrier);
    impl Drop for Finish<'_> {
        fn drop(&mut self) {
            self.0.wait();
        }
    }
    let _guard = SCRATCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let full = std::sync::Barrier::new(2);
    let done = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let keeper = scope.spawn(|| {
            let workers = PROCESS_SCRATCH_BUDGET / (2 * SCRATCH_RETAIN_CAP);
            let retained = std::sync::Barrier::new(workers + 1);
            let release = std::sync::Barrier::new(workers + 1);
            std::thread::scope(|scope| {
                let mut joins = Vec::new();
                for _ in 0..workers {
                    let (retained, release) = (&retained, &release);
                    joins.push(scope.spawn(move || {
                        drop(ScratchBuf::take(ScratchSlot::Source, SCRATCH_RETAIN_CAP));
                        drop(ScratchBuf::take(
                            ScratchSlot::Intermediate,
                            SCRATCH_RETAIN_CAP,
                        ));
                        retained.wait();
                        release.wait();
                    }));
                }
                retained.wait();
                full.wait();
                done.wait();
                release.wait();
                // Implicit scope completion can precede TLS destructors.
                // Join the OS threads before checking the idle-byte ledger.
                for join in joins {
                    join.join().unwrap();
                }
            });
        });
        let reader = scope.spawn(|| {
            full.wait();
            let _finish = Finish(&done);
            assert_eq!(
                RETAINED_BYTES.load(Ordering::Relaxed),
                PROCESS_SCRATCH_BUDGET
            );
            let file = ScratchFile::new(&[0x55; 32]);
            assert_eq!(&*read_source(&file.request(32, 0)).unwrap(), &[0x55; 32]);
            WORKER_SCRATCH.with_borrow(|scratch| assert!(scratch.source.is_empty()));
            let oversized = ScratchBuf::take(ScratchSlot::Source, SCRATCH_RETAIN_CAP + 1);
            assert_eq!(oversized.len(), SCRATCH_RETAIN_CAP + 1);
            drop(oversized);
            assert_eq!(
                RETAINED_BYTES.load(Ordering::Relaxed),
                PROCESS_SCRATCH_BUDGET
            );
        });
        keeper.join().unwrap();
        reader.join().unwrap();
    });
    assert_eq!(RETAINED_BYTES.load(Ordering::Relaxed), 0);
}

include!("scratch_bench.rs");
