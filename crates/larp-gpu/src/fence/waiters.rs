//! Fence events ordered by their threshold. A signal below every threshold
//! examines one entry, instead of walking and retaining the entire waiter Vec.
//! The fence lock still orders registration, event delivery and value rewinds.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) struct Waiters(BinaryHeap<Reverse<(u64, usize)>>);
impl Waiters {
    pub(super) const fn new() -> Self {
        Self(BinaryHeap::new())
    }

    pub(super) fn insert(&mut self, value: u64, event: usize) {
        self.0.push(Reverse((value, event)));
    }

    pub(super) fn reached(&mut self, value: u64, mut notify: impl FnMut(usize)) {
        while let Some(&Reverse((wanted, event))) = self.0.peek() {
            if wanted > value {
                break;
            }
            self.0.pop();
            notify(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_thresholds_and_repeated_event_handles_remain_independent() {
        let mut w = Waiters::new();
        for (value, event) in [(9, 1), (4, 2), (4, 2), (4, 3), (u64::MAX, 4)] {
            w.insert(value, event);
        }
        let mut ready = Vec::new();
        w.reached(3, |e| ready.push(e));
        assert!(ready.is_empty());
        w.reached(4, |e| ready.push(e));
        assert_eq!(ready, [2, 2, 3]);
        w.reached(4, |_| panic!("each registration signals only once"));
        w.reached(u64::MAX, |e| ready.push(e));
        assert_eq!(ready, [2, 2, 3, 1, 4]);
        assert!(w.0.is_empty());
    }

    #[test]
    fn rewinding_a_fence_preserves_waiters_above_the_latest_signal() {
        let mut w = Waiters::new();
        w.insert(10, 1);
        w.insert(100, 2);
        w.reached(50, |e| assert_eq!(e, 1));
        w.reached(5, |_| panic!("a rewind completes nothing"));
        w.insert(20, 3);
        w.reached(20, |e| assert_eq!(e, 3));
        w.reached(99, |_| panic!("threshold 100 remains registered"));
        w.reached(100, |e| assert_eq!(e, 2));
    }

    #[test]
    fn mixed_registrations_and_nonmonotonic_signals_match_the_original_vector() {
        let mut w = Waiters::new();
        let mut reference = Vec::new();
        let mut rng = 0x1234_5678_9abc_def0u64;
        for i in 0..20_000usize {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let value = rng % 1000;
            if rng & 3 != 0 {
                w.insert(value, i);
                reference.push((value, i));
            } else {
                let mut got = Vec::new();
                w.reached(value, |e| got.push(e));
                let mut expected = Vec::new();
                reference.retain(|&(wanted, e)| {
                    if wanted <= value {
                        expected.push(e);
                        false
                    } else {
                        true
                    }
                });
                got.sort_unstable();
                expected.sort_unstable();
                assert_eq!(got, expected);
                assert_eq!(w.0.len(), reference.len());
            }
        }
    }

    #[test]
    #[ignore = "CPU microbenchmark; run in release with --ignored --nocapture"]
    fn benchmark_unreached_fence_signals() {
        use std::{hint::black_box, time::Instant};
        let mut old: Vec<_> = (0..4096usize).map(|i| (1_000_000 + i as u64, i)).collect();
        let mut w = Waiters::new();
        for &(v, e) in &old {
            w.insert(v, e);
        }
        let began = Instant::now();
        for signal in 0..20_000u64 {
            old.retain(|&(value, _)| value > black_box(signal));
        }
        let before = began.elapsed();
        let began = Instant::now();
        for signal in 0..20_000u64 {
            w.reached(black_box(signal), |_| {});
        }
        let after = began.elapsed();
        assert_eq!(w.0.len(), old.len());
        println!(
            "fence_waiters registered=4096 signals=20000 scan_ms={:.3} heap_ms={:.3} ratio={:.2}",
            before.as_secs_f64() * 1000.,
            after.as_secs_f64() * 1000.,
            before.as_secs_f64() / after.as_secs_f64()
        );
    }
}
