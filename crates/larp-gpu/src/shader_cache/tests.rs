use super::*;
use larp_pipeline::CacheKey;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Barrier, Mutex};
use std::time::{Duration, Instant};

struct TestCache {
    cache: Cache,
    dir: PathBuf,
}

impl TestCache {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "larp-shader-return-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Relaxed),
        ));
        let cache = Cache::open(&dir).unwrap();
        Self { cache, dir }
    }
}

impl Drop for TestCache {
    fn drop(&mut self) {
        // Only this fixture's newly created directory, never a user's cache.
        std::fs::remove_dir_all(&self.dir).unwrap();
    }
}

fn sample(bytes: usize) -> HostShader {
    HostShader {
        stage: HwStage::Cs,
        dxil: (0..bytes).map(|n| (n % 251) as u8).collect(),
        user_data: vec![
            UserData {
                index: 0,
                slot: 2,
                root: RootType::Constants,
                dword: 3,
            },
            UserData {
                index: 5,
                slot: 7,
                root: RootType::Table,
                dword: 16,
            },
            UserData {
                index: 8,
                slot: 9,
                root: RootType::Other(123),
                dword: 1,
            },
        ],
        samplers: vec![[0x1234, 0x5678, 0x9abc, 0xdef0]],
        static_samplers: vec![StaticSampler::from_words([0x1234, 0x5678, 0x9abc, 0xdef0])],
        root_cbvs: vec![1, 5],
        root_srvs: vec![2, 250],
        root_uavs: vec![3, 255],
        root_indexed_views: vec![RootIndexedView {
            table_slot: 7,
            constant_slot: 2,
            constant_dword: 3,
            byte_offset: 64,
            shift: 5,
        }],
        half_views: vec![(7, 16)],
        half_accesses: 11,
        lds_meetings: [3, 4],
        constant_reads: vec![(7, 16, 64, 2)],
        slot_views: vec![(7, u32::MAX), (8, 123)],
    }
}

fn lookup(
    cache: &Cache,
    container: &[u8],
    translate: impl Fn(&[u8]) -> Result<HostShader, String> + Send + Sync,
) -> Result<HostShader, String> {
    cached(
        cache,
        "shader.dxil",
        &[1; 32],
        false,
        false,
        &[2; 32],
        container,
        translate,
    )
}

fn entry_path(cache: &Cache, container: &[u8]) -> PathBuf {
    let input = [&[1; 32][..], &[0, 0], &[2; 32], container].concat();
    let converter = Translate {
        id: "shader.dxil",
        translate: |_: &[u8]| -> Result<HostShader, String> { unreachable!() },
        made: OnceLock::new(),
    };
    cache.path_for(&CacheKey::new(&converter, &input))
}

#[test]
fn cold_return_moves_dxil_and_preserves_every_binding() {
    let test = TestCache::new();
    let shader = sample(4096);
    let expected = shader.clone();
    let original = shader.dxil.as_ptr();
    let source = Mutex::new(Some(shader));
    let got = lookup(&test.cache, b"cold", |_| {
        Ok(source.lock().unwrap().take().expect("translated once"))
    })
    .unwrap();
    assert_eq!(
        got.dxil.as_ptr(),
        original,
        "cold return must move the translator's DXIL allocation"
    );
    assert_eq!(got, expected);
    let stored = std::fs::read(entry_path(&test.cache, b"cold")).unwrap();
    assert_eq!(decode(&stored), Some(expected.clone()));
    let warm = lookup(&test.cache, b"cold", |_| {
        panic!("warm hit translated again")
    })
    .unwrap();
    assert_eq!(warm, expected);
}

#[test]
fn persistence_failure_keeps_translation_and_later_write_can_retry() {
    let test = TestCache::new();
    let path = entry_path(&test.cache, b"write-failure");
    let parent = path.parent().unwrap();
    // A file in place of the hash bucket deterministically fails publication
    // on Windows and Unix, without changing permissions or the user's disk.
    std::fs::write(parent, b"fixture blocks directory creation").unwrap();
    let shader = sample(1024);
    let original = shader.dxil.as_ptr();
    let expected = shader.clone();
    let source = Mutex::new(Some(shader));
    let got = lookup(&test.cache, b"write-failure", |_| {
        Ok(source
            .lock()
            .unwrap()
            .take()
            .expect("one translation despite failed persistence"))
    })
    .expect("a cache write failure must not lose a correct shader");
    assert_eq!(got.dxil.as_ptr(), original);
    assert_eq!(got, expected);
    assert!(!path.is_file());
    std::fs::remove_file(parent).unwrap();
    let retried = lookup(&test.cache, b"write-failure", |_| Ok(expected.clone())).unwrap();
    assert_eq!(retried, expected);
    assert!(path.is_file());
}

#[test]
fn translation_failure_is_reported_and_does_not_poison_retry() {
    let test = TestCache::new();
    let failed = lookup(&test.cache, b"retry", |_| {
        Err("fixture translation failure".into())
    })
    .unwrap_err();
    assert!(failed.contains("fixture translation failure"), "{failed}");
    assert!(!entry_path(&test.cache, b"retry").is_file());
    let expected = sample(64);
    assert_eq!(
        lookup(&test.cache, b"retry", |_| Ok(expected.clone())).unwrap(),
        expected
    );
}

#[test]
fn concurrent_cold_requests_translate_once() {
    const WORKERS: usize = 16;
    let test = TestCache::new();
    let barrier = Barrier::new(WORKERS);
    let calls = AtomicUsize::new(0);
    let expected = sample(64 * 1024);
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            let (cache, barrier, calls, expected) = (&test.cache, &barrier, &calls, &expected);
            scope.spawn(move || {
                barrier.wait();
                let got = lookup(cache, b"shared", |_| {
                    calls.fetch_add(1, Relaxed);
                    std::thread::sleep(Duration::from_millis(25));
                    Ok(expected.clone())
                })
                .unwrap();
                assert_eq!(&got, expected);
            });
        }
    });
    assert_eq!(calls.load(Relaxed), 1);
}

#[test]
fn damaged_entry_recovers_and_warm_result_is_identical() {
    let test = TestCache::new();
    let path = entry_path(&test.cache, b"damaged");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"VSH1\0\0").unwrap();
    let calls = AtomicUsize::new(0);
    let expected = sample(128);
    assert_eq!(
        lookup(&test.cache, b"damaged", |_| {
            calls.fetch_add(1, Relaxed);
            Ok(expected.clone())
        })
        .unwrap(),
        expected
    );
    assert_eq!(calls.load(Relaxed), 1);
    assert_eq!(
        lookup(&test.cache, b"damaged", |_| panic!("repaired entry missed")).unwrap(),
        expected
    );
}

#[test]
fn encoding_round_trips_all_stages_and_refuses_truncation_or_trailing_bytes() {
    let mut shader = sample(16);
    for stage in STAGES {
        shader.stage = stage;
        let mut encoded = encode(&shader);
        assert_eq!(decode(&encoded), Some(shader.clone()));
        for n in 0..encoded.len() {
            assert!(
                decode(&encoded[..n]).is_none(),
                "accepted truncated {stage:?} entry at {n}"
            );
        }
        encoded.push(0);
        assert!(decode(&encoded).is_none());
    }
}

#[test]
fn cache_identity_keeps_build_wave_diagnostics_rules_and_variants_separate() {
    let test = TestCache::new();
    let calls = AtomicUsize::new(0);
    for (id, build, wave32, diagnostics, rules, container) in [
        ("shader.dxil", 1, false, false, 2, &b"program"[..]),
        ("shader.dxil", 3, false, false, 2, &b"program"[..]),
        ("shader.dxil", 1, true, false, 2, &b"program"[..]),
        ("shader.dxil", 1, false, true, 2, &b"program"[..]),
        ("shader.dxil", 1, false, false, 4, &b"program"[..]),
        ("shader-quad-mask.dxil", 1, false, false, 2, &b"program"[..]),
        ("shader.dxil", 1, false, false, 2, &b"other"[..]),
    ] {
        let run = |_: &[u8]| {
            calls.fetch_add(1, Relaxed);
            Ok(sample(64))
        };
        let cold = cached(
            &test.cache,
            id,
            &[build; 32],
            wave32,
            diagnostics,
            &[rules; 32],
            container,
            run,
        )
        .unwrap();
        let warm = cached(
            &test.cache,
            id,
            &[build; 32],
            wave32,
            diagnostics,
            &[rules; 32],
            container,
            |_| panic!("same identity translated twice"),
        )
        .unwrap();
        assert_eq!(cold, warm);
    }
    assert_eq!(calls.load(Relaxed), 7);
}

#[test]
fn translated_dxil_is_identical_on_cold_and_warm_paths() {
    use super::page_boundary::{Operation, boundary_shader};
    use larp_shader::emit;

    // These synthetic console programs exercise the real decoder, IR,
    // resource tracking, lowering and DXIL serializer, without game inputs.
    for op in [
        Operation::GlobalLoad,
        Operation::GlobalStore,
        Operation::ScalarLoad,
    ] {
        let container = boundary_shader(op, 4, true);
        let expected = emit::translate(&container).unwrap();
        for wave32 in [false, true] {
            let test = TestCache::new();
            let cold = cached(
                &test.cache,
                "shader.dxil",
                &[1; 32],
                wave32,
                false,
                &[2; 32],
                &container,
                |bytes| emit::translate(bytes).map_err(|e| e.to_string()),
            )
            .unwrap();
            let warm = cached(
                &test.cache,
                "shader.dxil",
                &[1; 32],
                wave32,
                false,
                &[2; 32],
                &container,
                |_| panic!("warm translation missed"),
            )
            .unwrap();
            assert_eq!(cold, expected, "{op:?}, wave32 key={wave32}");
            assert_eq!(warm, expected, "{op:?}, wave32 key={wave32}");
        }
    }
}

#[test]
#[ignore = "requires the application Agility 620 SDK in D3D12 beside the test executable and SM 6.6 hardware"]
fn translated_cache_dispatch_survives_cold_warm_and_write_failure() {
    use larp_shader::emit::{self, host::Host};
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::{Interface, PCSTR};

    // Library test executables have no application Agility exports. Select
    // the same redistributable runtime explicitly before creating any device.
    // This ignored test is run alone; it changes no persistent configuration.
    let sdk = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("D3D12");
    assert!(
        sdk.join("D3D12Core.dll").is_file(),
        "provide the application test runtime"
    );
    let sdk = std::ffi::CString::new(sdk.to_str().unwrap()).unwrap();
    // SAFETY: the SDK path is terminated and alive through factory creation.
    unsafe {
        let mut config: Option<ID3D12SDKConfiguration1> = None;
        D3D12GetInterface(&CLSID_D3D12SDKConfiguration, &mut config).unwrap();
        let factory: ID3D12DeviceFactory = config
            .unwrap()
            .CreateDeviceFactory(620, PCSTR(sdk.as_ptr().cast()))
            .unwrap();
        factory.ApplyToGlobalState().unwrap();
        // Enable the globally selected runtime's layer, as Host::new does:
        // changing the factory's own configuration after ApplyToGlobalState
        // does not enable the layer on a globally created device.
        let mut debug: Option<ID3D12Debug> = None;
        D3D12GetDebugInterface(&mut debug).unwrap();
        debug.unwrap().EnableDebugLayer();
    }
    let host = Host::new().expect("SM 6.6 hardware device");
    let test = TestCache::new();
    super::page_boundary::resident_boundary_load(&host, |container| {
        lookup(&test.cache, container, |bytes| {
            emit::translate(bytes).map_err(|e| e.to_string())
        })
        .unwrap()
    });
    super::page_boundary::resident_boundary_load(&host, |container| {
        lookup(&test.cache, container, |_| {
            panic!("warm dispatch translated again")
        })
        .unwrap()
    });
    let unwritable = TestCache::new();
    super::page_boundary::resident_boundary_load(&host, |container| {
        let path = entry_path(&unwritable.cache, container);
        std::fs::write(path.parent().unwrap(), b"blocked hash bucket").unwrap();
        lookup(&unwritable.cache, container, |bytes| {
            emit::translate(bytes).map_err(|e| e.to_string())
        })
        .unwrap()
    });
    // SAFETY: the device and message buffers stay live throughout the reads.
    unsafe {
        let info: ID3D12InfoQueue = host.device.cast().expect("debug layer is active");
        for n in 0..info.GetNumStoredMessagesAllowedByRetrievalFilter() {
            let mut size = 0;
            info.GetMessage(n, None, &mut size).unwrap();
            let mut storage = vec![0u64; size.div_ceil(8)];
            let message = storage.as_mut_ptr().cast::<D3D12_MESSAGE>();
            info.GetMessage(n, Some(message), &mut size).unwrap();
            let m = &*message;
            assert!(
                !matches!(
                    m.Severity,
                    D3D12_MESSAGE_SEVERITY_CORRUPTION | D3D12_MESSAGE_SEVERITY_ERROR
                ),
                "D3D12 validation: {}",
                std::ffi::CStr::from_ptr(m.pDescription.cast()).to_string_lossy()
            );
        }
        host.device.GetDeviceRemovedReason().unwrap();
    }
}

// The pre-change path, kept only in this ignored benchmark so A/B uses the
// same compiler, allocator, payloads, disk and process. It deliberately drops
// the translated object and reads/decodes its just-published encoding.
fn legacy_lookup(cache: &Cache, input: &[u8], shader: &HostShader) -> HostShader {
    legacy_cached(cache, input, |_| Ok(shader.clone())).unwrap()
}

// Preserve the original cached()/Translate::convert control flow too, so the
// compiler sees the same error/retry/read scopes on the baseline warm path.
fn legacy_cached(
    cache: &Cache,
    container: &[u8],
    translate: impl Fn(&[u8]) -> Result<HostShader, String> + Send + Sync,
) -> Result<HostShader, String> {
    struct Legacy<F> {
        translate: F,
        ran: std::sync::atomic::AtomicBool,
    }
    impl<F: Fn(&[u8]) -> Result<HostShader, String> + Send + Sync> Converter for Legacy<F> {
        fn id(&self) -> &'static str {
            "shader.dxil"
        }
        fn version(&self) -> u32 {
            2
        }
        fn convert(&self, input: &[u8]) -> anyhow::Result<Vec<u8>> {
            self.ran.store(true, Relaxed);
            let shader = (self.translate)(&input[KEYED..]).map_err(anyhow::Error::msg)?;
            let _zone = larp_tracy::zone!("shader cache: encode");
            Ok(encode(&shader))
        }
    }
    let keyed = [&[1; 32][..], &[0, 0], &[2; 32], container].concat();
    let converter = Legacy {
        translate,
        ran: std::sync::atomic::AtomicBool::new(false),
    };
    for _ in 0..2 {
        let path = cache
            .get_or_convert(&converter, &keyed)
            .map_err(|e| format!("{e:#}"))?;
        let read = {
            let _zone = larp_tracy::zone!("shader cache: read");
            std::fs::read(&path).ok().and_then(|b| decode(&b))
        };
        if let Some(shader) = read {
            let (counter, what) = if converter.ran.load(Relaxed) {
                (&MISSES, "translated and cached")
            } else {
                (&HITS, "from the cache")
            };
            counter.fetch_add(1, Relaxed);
            tracing::trace!(path = %path.display(), "shader cache: {what}");
            return Ok(shader);
        }
        tracing::debug!(path = %path.display(), "shader cache: entry unreadable, translated again");
        let _ = std::fs::remove_file(&path);
    }
    MISSES.fetch_add(1, Relaxed);
    (converter.translate)(container)
}

#[test]
#[ignore = "release-mode shader-cache A/B benchmark; synthetic payloads, no game or driver timing"]
fn benchmark_cold_and_warm_return() {
    const RUNS: usize = 201;
    let summary = |label: &str, bytes: usize, mut times: Vec<Duration>| {
        times.sort_unstable();
        let us = |p: usize| times[(times.len() - 1) * p / 100].as_secs_f64() * 1e6;
        let throughput = times.len() as f64 / times.iter().sum::<Duration>().as_secs_f64();
        println!(
            "{label},dxil_bytes={bytes},n={},median_us={:.3},p95_us={:.3},p99_us={:.3},per_s={throughput:.1}",
            times.len(),
            us(50),
            us(95),
            us(99)
        );
    };
    for bytes in [4096, 300 * 1024, 2 * 1024 * 1024] {
        let cold_caches = [TestCache::new(), TestCache::new()];
        let warm_cache = TestCache::new();
        let shader = sample(bytes);
        let run = |which, cache: &Cache, input: &[u8]| {
            if which == 0 {
                legacy_lookup(cache, input, &shader)
            } else {
                lookup(cache, input, |_| Ok(shader.clone())).unwrap()
            }
        };
        let mut cold = [Vec::new(), Vec::new()];
        let mut warm = [Vec::new(), Vec::new()];
        for n in 0..RUNS + 10 {
            // Identical cold keys/buckets in separate fresh caches. Alternate
            // order to reduce filesystem/CPU drift without assigning different
            // relative files to the two implementations.
            let input = format!("{bytes}-{n}");
            for which in [n % 2, 1 - n % 2] {
                let began = Instant::now();
                let got = run(which, &cold_caches[which].cache, input.as_bytes());
                let elapsed = began.elapsed();
                assert_eq!(got, shader);
                std::hint::black_box(got);
                if n >= 10 {
                    cold[which].push(elapsed);
                }
            }
        }
        // Warm-only phase: both implementations read the exact same files,
        // independently of their cold allocation/write history. Prime through
        // the same helper and closure specialization used for the timed call.
        let keys: Vec<_> = (0..16).map(|n| format!("warm-{bytes}-{n}")).collect();
        for input in &keys {
            assert_eq!(run(1, &warm_cache.cache, input.as_bytes()), shader);
        }
        for n in 0..RUNS + 10 {
            let input = keys[n % keys.len()].as_bytes();
            for which in [n % 2, 1 - n % 2] {
                std::hint::black_box(run(which, &warm_cache.cache, input));
                let began = Instant::now();
                let got = run(which, &warm_cache.cache, input);
                let elapsed = began.elapsed();
                assert_eq!(got, shader);
                std::hint::black_box(got);
                if n >= 10 {
                    warm[which].push(elapsed);
                }
            }
        }
        for (label, times) in [
            ("cold_before", cold[0].clone()),
            ("cold_after", cold[1].clone()),
            ("warm_before", warm[0].clone()),
            ("warm_after", warm[1].clone()),
        ] {
            summary(label, bytes, times);
        }
    }
}
