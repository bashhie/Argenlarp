//! Shader containers shared by full digest and stage. Independent hash shards
//! and concurrent readers keep PSO worker lookups off one exclusive lock.

use super::Shader;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

const SHARDS: usize = 32;
type Key = ([u8; 32], &'static str);
type Shard = RwLock<Option<HashMap<Key, Arc<Shader>>>>;

pub(super) struct Shaders([Shard; SHARDS]);

impl Shaders {
    pub(super) const fn new() -> Self {
        Self([const { RwLock::new(None) }; SHARDS])
    }

    pub(super) fn get_or_insert(
        &self,
        stage: &'static str,
        digest: [u8; 32],
        make: impl FnOnce() -> Arc<Shader>,
    ) -> Arc<Shader> {
        let key = (digest, stage);
        let shard = &self.0[digest[0] as usize % SHARDS];
        {
            let held = shard.read().unwrap_or_else(|e| e.into_inner());
            if let Some(found) = held.as_ref().and_then(|m| m.get(&key)) {
                return found.clone();
            }
        }
        let mut held = shard.write().unwrap_or_else(|e| e.into_inner());
        // Recheck after upgrading: a concurrent first request must not copy
        // the container, allocate a Shader or initialize its cells twice.
        held.get_or_insert_with(HashMap::new)
            .entry(key)
            .or_insert_with(make)
            .clone()
    }

    pub(super) fn sample(&self, limit: usize) -> Option<(usize, Vec<Arc<Shader>>)> {
        let mut total = 0;
        let mut sample = Vec::new();
        for shard in &self.0 {
            let held = shard.try_read().ok()?;
            if let Some(map) = held.as_ref() {
                total += map.len();
                sample.extend(
                    map.values()
                        .take(limit.saturating_sub(sample.len()))
                        .cloned(),
                );
            }
        }
        Some((total, sample))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering::*};

    fn make(stage: &'static str) -> Arc<Shader> {
        Arc::new(Shader {
            stage,
            hash: "interner-test".into(),
            container: vec![42; 4096],
            translated: OnceLock::new(),
            unreplaced: OnceLock::new(),
            quad: OnceLock::new(),
            builder: OnceLock::new(),
        })
    }

    #[test]
    fn concurrent_requests_share_one_container_and_one_set_of_translation_cells() {
        let shaders = Shaders::new();
        let made = AtomicUsize::new(0);
        let start = std::sync::Barrier::new(16);
        std::thread::scope(|s| {
            let jobs: Vec<_> = (0..16)
                .map(|_| {
                    s.spawn(|| {
                        start.wait();
                        shaders.get_or_insert("compute", [17; 32], || {
                            made.fetch_add(1, Relaxed);
                            make("compute")
                        })
                    })
                })
                .collect();
            let all: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap()).collect();
            assert!(all.iter().all(|shader| Arc::ptr_eq(shader, &all[0])));
        });
        assert_eq!(made.load(Relaxed), 1);
        assert_eq!(shaders.sample(10).unwrap().0, 1);
    }

    #[test]
    fn full_digests_and_stages_remain_distinct_and_samples_stay_bounded() {
        let shaders = Shaders::new();
        let a = shaders.get_or_insert("compute", [9; 32], || make("compute"));
        let b = shaders.get_or_insert("pixel", [9; 32], || make("pixel"));
        let mut other = [9; 32];
        other[31] = 7; // same short logged hash, different full identity
        let c = shaders.get_or_insert("compute", other, || make("compute"));
        assert!(!Arc::ptr_eq(&a, &b));
        assert!(!Arc::ptr_eq(&a, &c));
        assert!(Arc::ptr_eq(
            &a,
            &shaders.get_or_insert("compute", [9; 32], || panic!("cache hit"))
        ));
        let (total, sample) = shaders.sample(1).unwrap();
        assert_eq!(total, 3);
        assert_eq!(sample.len(), 1);
        assert!(shaders.sample(0).unwrap().1.is_empty());
    }

    #[test]
    #[ignore = "synthetic CPU contention benchmark"]
    fn benchmark_parallel_shader_lookup() {
        use std::hint::black_box;
        use std::sync::Mutex;
        use std::time::Instant;
        const KEYS: usize = 1024;
        const PER_THREAD: usize = 100_000;
        let shaders = Shaders::new();
        let keys: Vec<_> = (0..KEYS)
            .map(|i| *blake3::hash(&i.to_le_bytes()).as_bytes())
            .collect();
        let baseline = Mutex::new(HashMap::new());
        for key in &keys {
            let shader = shaders.get_or_insert("compute", *key, || make("compute"));
            baseline.lock().unwrap().insert(*key, shader);
        }
        for threads in [1, 8, 16] {
            let began = Instant::now();
            std::thread::scope(|s| {
                for t in 0..threads {
                    let (keys, baseline) = (&keys, &baseline);
                    s.spawn(move || {
                        for i in 0..PER_THREAD {
                            let key = keys[(i * 17 + t * 31) % KEYS];
                            black_box(baseline.lock().unwrap().get(&key).unwrap().clone());
                        }
                    });
                }
            });
            let old = began.elapsed();
            let began = Instant::now();
            std::thread::scope(|s| {
                for t in 0..threads {
                    let (keys, shaders) = (&keys, &shaders);
                    s.spawn(move || {
                        for i in 0..PER_THREAD {
                            black_box(shaders.get_or_insert(
                                "compute",
                                keys[(i * 17 + t * 31) % KEYS],
                                || unreachable!(),
                            ));
                        }
                    });
                }
            });
            eprintln!(
                "shader interner A/B: {threads} threads, {} lookups; exclusive {:.3} ms, sharded {:.3} ms",
                threads * PER_THREAD,
                old.as_secs_f64() * 1000.0,
                began.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
}
