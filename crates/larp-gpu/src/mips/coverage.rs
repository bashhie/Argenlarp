//! Coverage of asynchronous storage completions. The contiguous prefix has no
//! tree node: the common single read and ordered chunks never allocate. Only
//! completions ahead of a gap enter the ordered fragment map. Merging removes
//! nodes directly, without a temporary Vec under the global mip-handle lock.

use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Coverage {
    prefix: usize,
    fragments: BTreeMap<usize, usize>,
}

impl Coverage {
    /// Returns newly covered bytes and actual overlap (touching is not overlap).
    /// The caller validates bounds against its owned request buffer first.
    pub(super) fn add(&mut self, from: usize, to: usize) -> (usize, bool) {
        if from >= to {
            return (0, false);
        }
        if to <= self.prefix {
            return (0, true);
        }
        if from <= self.prefix {
            let old = self.prefix;
            let mut end = to;
            let mut before = old;
            let mut twice = from < old;
            while let Some((&start, &stop)) = self.fragments.first_key_value() {
                if start > end {
                    break;
                }
                self.fragments.pop_first();
                twice |= start < to && stop > from;
                before += stop - start;
                end = end.max(stop);
            }
            self.prefix = end;
            return (end - before, twice);
        }
        let (mut start, mut end, mut before, mut twice) = (from, to, 0, false);
        while let Some((&s, &e)) = self.fragments.range(..=end).next_back() {
            if e < start {
                break;
            }
            self.fragments.remove(&s);
            twice |= s < to && e > from;
            before += e - s;
            start = start.min(s);
            end = end.max(e);
        }
        self.fragments.insert(start, end);
        (end - start - before, twice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_completions_need_no_fragment_nodes_and_duplicates_count_once() {
        let mut coverage = Coverage::default();
        for i in 0..1024 {
            assert_eq!(coverage.add(i * 4096, (i + 1) * 4096), (4096, false));
            assert!(coverage.fragments.is_empty());
        }
        assert_eq!(coverage.add(4096, 8192), (0, true));
        assert_eq!(coverage.add(0, 1024 * 4096), (0, true));
        assert_eq!(coverage.add(8, 8), (0, false));
    }

    #[test]
    fn out_of_order_adjacent_and_overlapping_reads_join_without_early_completion() {
        let mut coverage = Coverage::default();
        assert_eq!(coverage.add(8, 12), (4, false));
        assert_eq!(coverage.add(4, 8), (4, false));
        assert_eq!(coverage.prefix, 0);
        assert_eq!(coverage.add(6, 16), (4, true));
        assert_eq!(coverage.prefix, 0);
        assert_eq!(coverage.add(0, 4), (4, false));
        assert_eq!(coverage.prefix, 16);
        assert!(coverage.fragments.is_empty());
        assert_eq!(coverage.add(2, 20), (4, true));
        assert_eq!(coverage.prefix, 20);
    }

    #[test]
    fn arbitrary_completion_sequences_match_a_byte_coverage_oracle() {
        for seed in 1..128u64 {
            let mut rng = seed;
            let mut coverage = Coverage::default();
            let mut reference = [false; 256];
            let mut total = 0;
            for _ in 0..512 {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                let from = rng as usize % 256;
                let to = from + ((rng >> 32) as usize % (257 - from));
                let expected = (
                    reference[from..to].iter().filter(|&&b| !b).count(),
                    reference[from..to].iter().any(|&b| b),
                );
                assert_eq!(coverage.add(from, to), expected, "seed={seed} {from}..{to}");
                reference[from..to].fill(true);
                total += expected.0;
                assert_eq!(total, reference.iter().filter(|&&b| b).count());
                assert_eq!(
                    coverage.prefix,
                    reference.iter().take_while(|&&b| b).count()
                );
                let mut last = coverage.prefix;
                for (&start, &end) in &coverage.fragments {
                    assert!(start > last && start < end);
                    assert!(reference[start..end].iter().all(|&b| b));
                    last = end;
                }
            }
        }
    }

    #[test]
    fn near_address_limit_uses_lengths_without_end_overflow() {
        let mut coverage = Coverage::default();
        assert_eq!(coverage.add(usize::MAX - 16, usize::MAX), (16, false));
        assert_eq!(coverage.add(usize::MAX - 32, usize::MAX - 16), (16, false));
        assert_eq!(coverage.add(usize::MAX - 8, usize::MAX), (0, true));
        assert_eq!(coverage.add(0, usize::MAX - 32), (usize::MAX - 32, false));
        assert_eq!(coverage.prefix, usize::MAX);
    }

    #[test]
    #[ignore = "CPU microbenchmark; run in release with --ignored --nocapture"]
    fn benchmark_ordered_storage_completions() {
        use std::{hint::black_box, time::Instant};
        fn previous(landed: &mut BTreeMap<usize, usize>, from: usize, to: usize) {
            let joined: Vec<_> = landed
                .range(..=to)
                .rev()
                .take_while(|&(_, &e)| e >= from)
                .map(|(&s, &e)| (s, e))
                .collect();
            let (mut start, mut end) = (from, to);
            for (s, e) in joined {
                landed.remove(&s);
                start = start.min(s);
                end = end.max(e);
            }
            landed.insert(start, end);
        }
        let began = Instant::now();
        for _ in 0..10_000 {
            let mut old = BTreeMap::new();
            for i in 0..64 {
                previous(black_box(&mut old), i * 4096, (i + 1) * 4096);
            }
            black_box(old);
        }
        let before = began.elapsed();
        let began = Instant::now();
        for _ in 0..10_000 {
            let mut coverage = Coverage::default();
            for i in 0..64 {
                black_box(coverage.add(black_box(i * 4096), (i + 1) * 4096));
            }
            black_box(coverage);
        }
        let after = began.elapsed();
        println!(
            "storage_completions buffers=10000 chunks=64 tree_ms={:.3} prefix_ms={:.3} ratio={:.2}",
            before.as_secs_f64() * 1000.,
            after.as_secs_f64() * 1000.,
            before.as_secs_f64() / after.as_secs_f64()
        );
    }
}
