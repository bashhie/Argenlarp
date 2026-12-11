//! Standalone CPU A/B for the production interner/range implementations.
//! `rustc --edition 2024 -O tools/gen2-cpu-bench.rs -o <external-path.exe>`
//! Synthetic metadata work only; this does not measure frame times or FPS.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hint::black_box;
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct Shader;
#[path = "../crates/larp-gpu/src/pipeline/interner.rs"]
mod interner;
#[path = "../crates/larp-gpu/src/heaps/ranges.rs"]
mod ranges;

fn shader_lookups() {
    const KEYS: usize = 1024;
    const LOOKUPS: usize = 40_000;
    let shaders = interner::Shaders::new();
    let baseline = Mutex::new(HashMap::new());
    let keys: Vec<_> = (0..KEYS)
        .map(|i| {
            let mut key = [0; 32];
            key[..8].copy_from_slice(&(i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).to_le_bytes());
            key
        })
        .collect();
    for &key in &keys {
        let shader = shaders.get_or_insert("compute", key, || Arc::new(Shader));
        baseline.lock().unwrap().insert(key, shader);
    }
    assert_eq!(shaders.sample(0).unwrap().0, KEYS);
    for threads in [1, 8, 16] {
        let began = Instant::now();
        std::thread::scope(|scope| {
            for thread in 0..threads {
                let (keys, baseline) = (&keys, &baseline);
                scope.spawn(move || {
                    for i in 0..LOOKUPS {
                        let key = keys[(i * 17 + thread * 31) % KEYS];
                        let found = baseline
                            .lock()
                            .unwrap()
                            .get(black_box(&key))
                            .unwrap()
                            .clone();
                        black_box(found);
                    }
                });
            }
        });
        let old = began.elapsed();
        let began = Instant::now();
        std::thread::scope(|scope| {
            for thread in 0..threads {
                let (keys, shaders) = (&keys, &shaders);
                scope.spawn(move || {
                    for i in 0..LOOKUPS {
                        black_box(shaders.get_or_insert(
                            "compute",
                            black_box(keys[(i * 17 + thread * 31) % KEYS]),
                            || unreachable!(),
                        ));
                    }
                });
            }
        });
        println!(
            "shader_lookup,{threads},{},{:.3},{:.3}",
            threads * LOOKUPS,
            old.as_secs_f64() * 1000.0,
            began.elapsed().as_secs_f64() * 1000.0
        );
    }
}

fn free_ranges() {
    const STEPS: usize = 100_000;
    for holes in [1, 16, 1024] {
        let capacity = (holes * 2) as u64;
        let mut indexed = ranges::Ranges::new(capacity);
        let allocated: Vec<_> = (0..capacity).map(|_| indexed.take(1).unwrap()).collect();
        let mut baseline = BTreeMap::new();
        for &at in allocated.iter().step_by(2) {
            assert!(indexed.put(at, 1));
            baseline.insert(at, 1u64);
        }
        assert_eq!(indexed.bytes(), holes as u64);
        let began = Instant::now();
        for _ in 0..STEPS {
            black_box(baseline.iter().find(|&(_, &len)| len >= black_box(2)));
        }
        let old = began.elapsed();
        let began = Instant::now();
        for _ in 0..STEPS {
            black_box(indexed.fits(black_box(2)));
        }
        println!(
            "fragmented_miss,{holes},{STEPS},{:.3},{:.3}",
            old.as_secs_f64() * 1000.0,
            began.elapsed().as_secs_f64() * 1000.0
        );
    }
    let mut indexed = ranges::Ranges::new(2048);
    let mut baseline = BTreeMap::from([(0, 2048u64)]);
    let began = Instant::now();
    for _ in 0..STEPS {
        let (&at, &len) = baseline
            .iter()
            .find(|&(_, &len)| len >= black_box(1))
            .unwrap();
        baseline.remove(&at);
        baseline.insert(at + 1, len - 1);
        baseline.remove(&(at + 1));
        baseline.insert(at, len);
    }
    let old = began.elapsed();
    let began = Instant::now();
    for _ in 0..STEPS {
        let at = indexed.take(black_box(1)).unwrap();
        assert!(indexed.put(at, 1));
    }
    println!(
        "unfragmented_reuse,1,{STEPS},{:.3},{:.3}",
        old.as_secs_f64() * 1000.0,
        began.elapsed().as_secs_f64() * 1000.0
    );
}

fn held_queue() {
    for count in [128, 4096, 16384] {
        let items: Vec<_> = (0..count).map(|i| [i as u64; 10]).collect();
        let mut old = items.clone();
        let mut new = VecDeque::from(items);
        let began = Instant::now();
        while !old.is_empty() {
            black_box(old.remove(0));
        }
        let previous = began.elapsed();
        let began = Instant::now();
        while let Some(item) = new.pop_front() {
            black_box(item);
        }
        println!(
            "held_queue,1,{count},{:.3},{:.3}",
            previous.as_secs_f64() * 1000.0,
            began.elapsed().as_secs_f64() * 1000.0
        );
    }
}

fn main() {
    println!("workload,threads_or_holes,operations,previous_ms,current_ms");
    match std::env::args().nth(1).as_deref() {
        Some("ranges") => free_ranges(),
        Some("shaders") => shader_lookups(),
        Some("queue") => held_queue(),
        Some("hardware") => {
            println!(
                "logical_processors={:?} sse4.2={} avx={} avx2={} fma={}",
                std::thread::available_parallelism(),
                std::is_x86_feature_detected!("sse4.2"),
                std::is_x86_feature_detected!("avx"),
                std::is_x86_feature_detected!("avx2"),
                std::is_x86_feature_detected!("fma")
            );
        }
        _ => {
            shader_lookups();
            free_ranges();
            held_queue();
        }
    }
}
