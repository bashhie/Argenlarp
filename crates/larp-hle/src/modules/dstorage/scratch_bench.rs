// Controlled replay of real source reads and the zlib-before-BCPack stage.
// The fresh control below matches the fork base's read_source/unpacked_source.
// No BCPack decode, GPU upload, queue scheduling or gameplay is timed here.

fn fresh_unpacked_source(request: &Request, two_stage: bool) -> Result<Vec<u8>, HRESULT> {
    let mut source = vec![0; request.source_size as usize];
    read_into(request, &mut source)?;
    if two_stage {
        let mut packed = vec![0; request.intermediate_size as usize];
        let n = inflate(&source, &mut packed)?;
        packed.truncate(n);
        Ok(packed)
    } else {
        Ok(source)
    }
}

fn replay_scratch_read(request: &Request, two_stage: bool, reuse: bool, expected: Option<&[u8]>) {
    if reuse {
        let bytes = unpacked_source(request, u8::from(two_stage)).unwrap();
        if let Some(expected) = expected {
            assert_eq!(&*bytes, expected);
        }
        std::hint::black_box(&*bytes);
    } else {
        let bytes = fresh_unpacked_source(request, two_stage).unwrap();
        if let Some(expected) = expected {
            assert_eq!(bytes, expected);
        }
        std::hint::black_box(&bytes);
    }
}

#[test]
#[ignore = "optimized source-read replay; run alone with --nocapture --test-threads=1"]
fn benchmark_worker_scratch_file_reads() {
    scratch_file_replay(&[false, true, true, false, false, true, true, false]);
}

#[test]
#[ignore = "separate-process memory control; run alone under the process sampler"]
fn benchmark_worker_scratch_fresh_memory() {
    scratch_file_replay(&[false; 4]);
}

#[test]
#[ignore = "separate-process memory control; run alone under the process sampler"]
fn benchmark_worker_scratch_reuse_memory() {
    scratch_file_replay(&[true; 4]);
}

fn scratch_file_replay(modes: &[bool]) {
    use std::time::Instant;
    let _guard = SCRATCH_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let sizes = [512 << 10, 1 << 20, 2 << 20, 768 << 10];
    let iterations = 128;
    eprintln!(
        "kind,workers,repeat,mode,requests,wall_ms,p50_us,p95_us,p99_us,variance_us2,idle_capacity_bytes"
    );
    for two_stage in [false, true] {
        let payloads: Vec<_> = sizes
            .iter()
            .map(|&size| {
                (0..size)
                    .map(|i| (i as u8).wrapping_mul(73).wrapping_add(19))
                    .collect::<Vec<_>>()
            })
            .collect();
        let owners: Vec<_> = payloads
            .iter()
            .map(|payload| {
                ScratchFile::new(&if two_stage {
                    stored_zlib(payload)
                } else {
                    payload.clone()
                })
            })
            .collect();
        // Only immutable file objects cross threads. The owner remains here
        // until every worker joins; each uses FileExt::seek_read, never seek.
        let files: Vec<_> = owners
            .iter()
            .zip(&payloads)
            .map(|(file, payload)| {
                (
                    file.file as usize,
                    unsafe { &*file.file }.state.file.metadata().unwrap().len() as usize,
                    payload.len(),
                )
            })
            .collect();
        for workers in [1, 8] {
            for (repeat, &reuse) in modes.iter().enumerate() {
                let ready = std::sync::Barrier::new(workers);
                let results = std::thread::scope(|scope| {
                    let jobs: Vec<_> = (0..workers)
                        .map(|_| {
                            let files = &files;
                            let payloads = &payloads;
                            let ready = &ready;
                            scope.spawn(move || {
                                let mut samples = Vec::with_capacity(iterations);
                                let request = |i: usize| {
                                    let k = i % files.len();
                                    let (file, len, decoded) = files[k];
                                    Request {
                                        source: file as *const c_void,
                                        intermediate_size: decoded as u32,
                                        ..test_req(len as u32, if two_stage { ZLIB | 2 } else { 0 })
                                    }
                                };
                                for i in 0..8 {
                                    replay_scratch_read(
                                        &request(i),
                                        two_stage,
                                        reuse,
                                        Some(&payloads[i % files.len()]),
                                    );
                                }
                                ready.wait();
                                let started = Instant::now();
                                for i in 0..iterations {
                                    let request = request(i);
                                    let begin = Instant::now();
                                    replay_scratch_read(&request, two_stage, reuse, None);
                                    samples.push(begin.elapsed().as_nanos() as u64);
                                }
                                let wall = started.elapsed().as_secs_f64() * 1e3;
                                let capacity = WORKER_SCRATCH.with_borrow(|scratch| {
                                    scratch.source.capacity() + scratch.intermediate.capacity()
                                });
                                (samples, capacity, wall)
                            })
                        })
                        .collect();
                    jobs.into_iter()
                        .map(|job| job.join().unwrap())
                        .collect::<Vec<_>>()
                });
                let wall = results
                    .iter()
                    .map(|(_, _, wall)| *wall)
                    .fold(0f64, f64::max);
                let capacity: usize = results.iter().map(|(_, capacity, _)| capacity).sum();
                let mut samples: Vec<_> = results
                    .into_iter()
                    .flat_map(|(samples, _, _)| samples)
                    .collect();
                samples.sort_unstable();
                let us = |percent: usize| samples[(samples.len() - 1) * percent / 100] as f64 / 1e3;
                let average =
                    samples.iter().map(|&v| v as f64 / 1e3).sum::<f64>() / samples.len() as f64;
                let variance = samples
                    .iter()
                    .map(|&v| (v as f64 / 1e3 - average).powi(2))
                    .sum::<f64>()
                    / samples.len() as f64;
                eprintln!(
                    "{},{workers},{repeat},{},{},{wall:.3},{:.3},{:.3},{:.3},{variance:.3},{capacity}",
                    if two_stage {
                        "file-zlib-stage"
                    } else {
                        "file-plain"
                    },
                    if reuse { "reuse" } else { "fresh" },
                    samples.len(),
                    us(50),
                    us(95),
                    us(99)
                );
                assert_eq!(RETAINED_BYTES.load(Ordering::Relaxed), 0);
            }
        }
    }
}
