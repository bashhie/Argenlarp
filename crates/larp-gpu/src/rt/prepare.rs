//! CPU preparation for batched DXR builds. Scratch boundaries keep the title's
//! exact strict-successor rule; instance tables are shared only within one
//! recording and only while the immutable BLAS snapshot has the same identity.

use std::sync::Arc;

pub(super) struct ScratchOrder(Vec<u64>);
impl ScratchOrder {
    pub(super) fn new(addresses: impl IntoIterator<Item = u64>) -> Self {
        let mut addresses: Vec<_> = addresses.into_iter().filter(|&at| at != 0).collect();
        addresses.sort_unstable();
        addresses.dedup();
        Self(addresses)
    }

    /// Duplicated scratch addresses are not boundaries for each other. A later
    /// buffer's address cannot extend this buffer's remaining range.
    pub(super) fn range(&self, at: u64, left: u64) -> u64 {
        let i = self.0.partition_point(|&next| next <= at);
        self.0.get(i).map_or(left, |&next| left.min(next - at))
    }
}

pub(super) struct TableLayout {
    pub(super) offsets: usize,
    pub(super) bytes: usize,
}
impl TableLayout {
    pub(super) fn new(entries: usize) -> Option<Self> {
        // Each mapping is two u64s, hence offsets start on 16 bytes even with
        // an odd entry count. Both root SRVs retain a nonempty empty-table span.
        let offsets = entries.checked_mul(16)?.max(16);
        let bytes = offsets.checked_add(entries.checked_mul(4)?.max(16))?;
        Some(Self { offsets, bytes })
    }
}

pub(super) struct TableUploads<T> {
    last: Option<(Arc<T>, [u64; 2])>,
}
impl<T> TableUploads<T> {
    pub(super) fn new() -> Self {
        Self { last: None }
    }

    pub(super) fn get(
        &mut self,
        snapshot: &Arc<T>,
        upload: impl FnOnce(&T) -> Option<[u64; 2]>,
    ) -> Option<[u64; 2]> {
        if let Some((previous, addresses)) = &self.last
            && Arc::ptr_eq(previous, snapshot)
        {
            return Some(*addresses);
        }
        // Publish only a complete upload. On failure the earlier table is
        // still owned but can never answer a request for a different snapshot.
        let addresses = upload(snapshot)?;
        self.last = Some((snapshot.clone(), addresses));
        Some(addresses)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear(addresses: &[u64], at: u64, left: u64) -> u64 {
        addresses
            .iter()
            .filter(|&&a| a > at)
            .min()
            .map_or(left, |&next| left.min(next - at))
    }

    #[test]
    fn sorted_boundaries_preserve_unsorted_duplicate_zero_and_buffer_end_behavior() {
        let addresses = [0, 0x5000, 0x2000, 0x2000, 0x1000, u64::MAX];
        let order = ScratchOrder::new(addresses);
        for at in [0, 0x1000, 0x1500, 0x2000, 0x5000, u64::MAX - 1, u64::MAX] {
            for left in [0, 1, 0x100, 0x8000, u64::MAX] {
                assert_eq!(order.range(at, left), linear(&addresses, at, left));
            }
        }
        assert_eq!(ScratchOrder::new([]).range(7, 999), 999);
    }

    #[test]
    fn all_short_scratch_batches_match_the_original_search() {
        for mut sequence in 0..4096u32 {
            let mut addresses = [0; 6];
            for at in &mut addresses {
                *at = u64::from(sequence & 3) * 256;
                sequence >>= 2;
            }
            let order = ScratchOrder::new(addresses);
            for at in addresses {
                assert_eq!(order.range(at, 1024), linear(&addresses, at, 1024));
            }
        }
    }

    #[test]
    fn layouts_pack_both_arrays_with_checked_sizes_and_aligned_roots() {
        for entries in 0..4097 {
            let layout = TableLayout::new(entries).unwrap();
            assert_eq!(layout.offsets % 16, 0);
            assert!(layout.offsets >= entries * 16);
            assert!(layout.bytes >= layout.offsets + entries * 4);
            assert!(layout.bytes >= 32);
        }
        assert!(TableLayout::new(usize::MAX).is_none());
        assert!(TableLayout::new(usize::MAX / 16).is_none());
    }

    #[test]
    fn one_snapshot_uses_one_upload_and_a_new_identity_always_uploads_again() {
        let a = Arc::new(vec![7, 11, 13]);
        let b = Arc::new(vec![7, 11, 13]);
        let mut cache = TableUploads::new();
        let mut uploads = 0;
        for _ in 0..128 {
            assert_eq!(
                cache.get(&a, |_| {
                    uploads += 1;
                    Some([256, 512])
                }),
                Some([256, 512])
            );
        }
        assert_eq!(uploads, 1);
        assert_eq!(
            cache.get(&b, |_| {
                uploads += 1;
                Some([1024, 2048])
            }),
            Some([1024, 2048])
        );
        assert_eq!(uploads, 2);
        assert_eq!(Arc::strong_count(&a), 1, "replaced CPU snapshot released");
        assert_eq!(Arc::strong_count(&b), 2);
    }

    #[test]
    fn failed_upload_does_not_publish_a_partial_or_stale_table() {
        let a = Arc::new(1);
        let b = Arc::new(2);
        let mut cache = TableUploads::new();
        assert_eq!(cache.get(&a, |_| Some([16, 32])), Some([16, 32]));
        assert!(cache.get(&b, |_| None).is_none());
        assert_eq!(Arc::strong_count(&b), 1);
        assert_eq!(cache.get(&a, |_| panic!("existing upload")), Some([16, 32]));
        assert_eq!(cache.get(&b, |_| Some([48, 64])), Some([48, 64]));
    }

    #[test]
    #[ignore = "CPU microbenchmark; run in release with --ignored --nocapture"]
    fn benchmark_scratch_boundaries() {
        use std::{hint::black_box, time::Instant};
        for count in [64usize, 256, 1024, 4096] {
            let addresses: Vec<_> = (0..count).rev().map(|i| 256 * i as u64 + 4096).collect();
            let rounds = (65536 / count).max(8);
            let began = Instant::now();
            for _ in 0..rounds {
                for &at in &addresses {
                    black_box(linear(black_box(&addresses), at, 1 << 24));
                }
            }
            let before = began.elapsed();
            let began = Instant::now();
            for _ in 0..rounds {
                let order = ScratchOrder::new(black_box(addresses.iter().copied()));
                for &at in &addresses {
                    black_box(order.range(at, 1 << 24));
                }
            }
            let after = began.elapsed();
            println!(
                "rt_scratch count={count} rounds={rounds} linear_ms={:.3} sorted_including_prepare_ms={:.3} ratio={:.2}",
                before.as_secs_f64() * 1000.,
                after.as_secs_f64() * 1000.,
                before.as_secs_f64() / after.as_secs_f64()
            );
        }
    }
}
