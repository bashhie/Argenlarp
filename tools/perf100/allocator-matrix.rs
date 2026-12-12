#![allow(dead_code)]
// Standalone synthetic driver. Modules are extracted from preserved revisions.
const STEP: u64 = 64 << 10;
mod bitmap;
mod sorted_vec;
mod deque;
mod word;
mod fast;
use std::{hint::black_box, time::Instant};

trait Allocator {
    fn new(bytes: u64) -> Self;
    fn first(&self, bytes: u64) -> Option<u64>;
    fn take(&mut self, at: u64, bytes: u64);
    fn give(&mut self, at: u64, bytes: u64);
    fn bytes(&self) -> u64;
    fn metadata(&self) -> usize;
}
macro_rules! adapter {
    ($module:ident) => {
        impl Allocator for $module::Pages {
            fn new(bytes: u64) -> Self { Self::new(bytes) }
            fn first(&self, bytes: u64) -> Option<u64> { self.first(bytes) }
            fn take(&mut self, at: u64, bytes: u64) { self.take(at, bytes) }
            fn give(&mut self, at: u64, bytes: u64) { self.give(at, bytes) }
            fn bytes(&self) -> u64 { self.bytes() }
            fn metadata(&self) -> usize { self.metadata_bytes() }
        }
    };
}
adapter!(bitmap);
adapter!(sorted_vec);
adapter!(deque);
adapter!(word);
adapter!(fast);
const ARMS: [&str; 5] = ["bitmap", "sorted_vec", "deque", "word", "fast"];

fn layout(count: usize, scenario: &str, need: usize) -> Vec<bool> {
    match scenario {
        "contiguous" => vec![true; count],
        "tail129" => (0..count).map(|at| at >= count.saturating_sub(129) || at % 2 == 1).collect(),
        "sparse" => (0..count).map(|at| at < need || at % 8 == 0).collect(),
        "near-full" => (0..count).map(|at| at >= count - need).collect(),
        "fragmented" => (0..count).map(|at| at % (need + 1) < need).collect(),
        "failure" => vec![false; count],
        "fragmented-failure" => (0..count).map(|at| at % need != 0).collect(),
        _ => panic!("unknown scenario"),
    }
}

fn prepare<A: Allocator>(free: &[bool]) -> A {
    let mut pages = A::new(free.len() as u64 * STEP);
    for (at, &available) in free.iter().enumerate() {
        if !available { pages.take(at as u64 * STEP, STEP); }
    }
    pages
}

fn verify<A: Allocator>() {
    // Oracle and invalid requests are outside all timed regions.
    for count in [0usize, 1, 63, 64, 65, 129, 1024, 2048] {
        let mut pages = A::new(count as u64 * STEP);
        let mut free = vec![true; count];
        let mut held = Vec::new();
        let mut seed = 17u64;
        for round in 0..4096 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            if round % 3 == 0 && !held.is_empty() {
                let (at, len) = held.swap_remove(seed as usize % held.len());
                pages.give(at as u64 * STEP, len as u64 * STEP);
                free[at..at + len].fill(true);
            } else if count != 0 {
                let need = 1 + (seed >> 16) as usize % count.min(129);
                let expected = free.windows(need).position(|run| run.iter().all(|&v| v));
                assert_eq!(pages.first(need as u64 * STEP), expected.map(|at| at as u64 * STEP));
                if let Some(at) = expected {
                    pages.take(at as u64 * STEP, need as u64 * STEP);
                    free[at..at + need].fill(false);
                    held.push((at, need));
                }
            }
            assert_eq!(pages.bytes(), free.iter().filter(|&&v| v).count() as u64 * STEP);
        }
        assert_eq!(pages.first(0), None);
        assert_eq!(pages.first(STEP + 1), None);
        assert_eq!(pages.first(u64::MAX - (STEP - 1)), None);
        for (at, len) in held { pages.give(at as u64 * STEP, len as u64 * STEP); }
        if count != 0 { assert_eq!(pages.first(count as u64 * STEP), Some(0)); }
    }
}

fn sample(count: usize, need: usize, scenario: &str, arm: usize, round: usize,
          metric: &str, operations: usize, ns: u128) {
    println!("{{\"kind\":\"sample\",\"pages\":{count},\"need\":{need},\"scenario\":\"{scenario}\",\"arm\":\"{}\",\"round\":{round},\"metric\":\"{metric}\",\"operations\":{operations},\"ns\":{ns}}}", ARMS[arm]);
}

fn trial<A: Allocator>(count: usize, need: usize, scenario: &str, arm: usize, round: usize) {
    let free = layout(count, scenario, need);
    let expected = free.windows(need).position(|run| run.iter().all(|&v| v)).map(|at| at as u64 * STEP);
    let failure = scenario.ends_with("failure");
    assert_eq!(expected.is_none(), failure, "benchmark must succeed unless labeled failure");
    let mut pages = prepare::<A>(&free);
    assert_eq!(pages.first(need as u64 * STEP), expected);
    let bytes = need as u64 * STEP;
    let operations = 1024;
    let began = Instant::now();
    if failure {
        for _ in 0..operations { black_box(black_box(&pages).first(black_box(bytes))); }
    } else {
        for _ in 0..operations {
            let at = black_box(&pages).first(black_box(bytes)).unwrap();
            pages.take(at, bytes);
            pages.give(at, bytes);
        }
    }
    let ns = began.elapsed().as_nanos();
    assert_eq!(pages.first(bytes), expected);
    sample(count, need, scenario, arm, round, if failure { "failed-search-batch" } else { "cycle-batch" }, operations, ns);
    // Individual timings include clock overhead, reported separately. They
    // never use batch percentiles as individual-operation tail latency.
    for _ in 0..128 {
        let began = Instant::now();
        let at = black_box(&pages).first(black_box(bytes));
        if let Some(at) = at { pages.take(at, bytes); }
        let alloc_ns = began.elapsed().as_nanos();
        let free_ns = at.map(|at| {
            let began = Instant::now();
            pages.give(black_box(at), black_box(bytes));
            began.elapsed().as_nanos()
        });
        sample(count, need, scenario, arm, round, if failure { "failed-search-individual" } else { "allocation-individual" }, 1, alloc_ns);
        if let Some(ns) = free_ns { sample(count, need, scenario, arm, round, "return-individual", 1, ns); }
    }
    if round == 0 {
        let runs: Vec<usize> = free.split(|&v| !v).filter(|run| !run.is_empty()).map(<[bool]>::len).collect();
        println!("{{\"kind\":\"layout\",\"pages\":{count},\"need\":{need},\"scenario\":\"{scenario}\",\"arm\":\"{}\",\"metadata_bytes\":{},\"free_pages\":{},\"free_runs\":{},\"largest_run\":{}}}",
            ARMS[arm], pages.metadata(), free.iter().filter(|&&v| v).count(), runs.len(), runs.iter().max().copied().unwrap_or(0));
    }
}

fn churn<A: Allocator>(count: usize, arm: usize, round: usize, operations: usize) {
    let mut pages = A::new(count as u64 * STEP);
    let mut held = Vec::with_capacity(count);
    let mut seed = 0x5eeda11u64;
    let mut failures = 0;
    let mut observations = Vec::with_capacity(operations / 257 + 1);
    let began = Instant::now();
    for index in 0..operations {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let observe = index % 257 == 0;
        let clock = observe.then(Instant::now);
        let (metric, need) = if !held.is_empty() && seed % 3 == 0 {
            let (at, bytes) = held.swap_remove((seed >> 16) as usize % held.len());
            pages.give(at, bytes);
            ("return-individual", bytes / STEP)
        } else {
            let need = 1 + (seed >> 32) % 129;
            if let Some(at) = pages.first(black_box(need * STEP)) {
                pages.take(at, need * STEP);
                held.push((at, need * STEP));
                ("allocation-individual", need)
            } else {
                failures += 1;
                ("failed-search-individual", need)
            }
        };
        if let Some(clock) = clock { observations.push((metric, need, clock.elapsed().as_nanos())); }
    }
    let elapsed = began.elapsed().as_nanos();
    let scenario = if operations >= 1_000_000 { "long-churn" } else { "mixed" };
    sample(count, 0, scenario, arm, round, "throughput-batch", operations, elapsed);
    for (metric, need, ns) in observations { sample(count, need as usize, scenario, arm, round, metric, 1, ns); }
    println!("{{\"kind\":\"churn\",\"pages\":{count},\"arm\":\"{}\",\"round\":{round},\"scenario\":\"{scenario}\",\"failures\":{failures},\"held\":{},\"free_bytes\":{},\"metadata_bytes\":{}}}",
        ARMS[arm], held.len(), pages.bytes(), pages.metadata());
    for (at, bytes) in held { pages.give(at, bytes); }
    assert_eq!(pages.bytes(), count as u64 * STEP);
    assert_eq!(pages.first(count as u64 * STEP), Some(0));
}

fn returns<A: Allocator>(count: usize, arm: usize, round: usize, shuffled: bool) {
    let mut pages = A::new(count as u64 * STEP);
    let mut order: Vec<_> = (0..count).step_by(2).collect();
    let mut seed = 17u64;
    if shuffled {
        for i in (1..order.len()).rev() {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            order.swap(i, seed as usize % (i + 1));
        }
    }
    for &at in &order { pages.take(at as u64 * STEP, STEP); }
    let began = Instant::now();
    for &at in &order { pages.give(black_box(at as u64 * STEP), STEP); }
    let ns = began.elapsed().as_nanos();
    assert_eq!(pages.bytes(), count as u64 * STEP);
    sample(count, 1, if shuffled { "return-shuffled" } else { "return-forward" }, arm, round, "return-batch", order.len(), ns);
}

macro_rules! dispatch {
    ($arm:expr, $function:ident, $($argument:expr),*) => {
        match $arm {
            0 => $function::<bitmap::Pages>($($argument),*),
            1 => $function::<sorted_vec::Pages>($($argument),*),
            2 => $function::<deque::Pages>($($argument),*),
            3 => $function::<word::Pages>($($argument),*),
            _ => $function::<fast::Pages>($($argument),*),
        }
    };
}

fn main() {
    for arm in 0..5 { dispatch!(arm, verify, ); }
    println!("{{\"kind\":\"correctness\",\"status\":\"TESTED\",\"arms\":5,\"operations_per_arm\":32768}}");
    if std::env::args().any(|value| value == "--verify-only") { return; }
    for _ in 0..2048 {
        let clock = Instant::now();
        println!("{{\"kind\":\"clock-overhead\",\"ns\":{}}}", clock.elapsed().as_nanos());
    }
    for round in 0..10 {
        for count in [64usize, 1024, 2048] {
            for need in [1usize, 2, 4, 8, 16, 32, 64, 129].into_iter().filter(|&n| n <= count) {
                for scenario in ["contiguous", "tail129", "sparse", "near-full", "fragmented", "failure", "fragmented-failure"] {
                    for offset in 0..5 {
                        let arm = (round + offset) % 5;
                        dispatch!(arm, trial, count, need, scenario, arm, round);
                    }
                }
            }
            for offset in 0..5 {
                let arm = (round + offset) % 5;
                dispatch!(arm, churn, count, arm, round, 16384);
                dispatch!(arm, churn, count, arm, round, 1_000_000);
                dispatch!(arm, returns, count, arm, round, false);
                dispatch!(arm, returns, count, arm, round, true);
            }
        }
    }
}
