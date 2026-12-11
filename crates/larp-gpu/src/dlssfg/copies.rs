//! Bounded reuse of frame-generation inputs. VODKA v0.5.2 uses twelve input
//! slots; here a slot is reused only after all recording, GPU and presenter
//! owners release it, rather than by a wrapping frame counter.

use std::sync::Arc;

pub(super) const MAX_SLOTS: usize = 12;

/// Under pressure keep one idle input ready for the next native frame. Every
/// recording, GPU or presenter owner remains authoritative, including after a
/// resize or provider switch. Return released bytes for the memory report.
pub(super) fn trim<T>(slots: &mut Vec<Arc<T>>, bytes: impl Fn(&T) -> u64) -> u64 {
    let keep = slots.iter().rposition(|slot| Arc::strong_count(slot) == 1);
    let mut i = 0;
    let mut released = 0u64;
    slots.retain(|slot| {
        let retain = Some(i) == keep || Arc::strong_count(slot) != 1;
        i += 1;
        if !retain {
            released = released.saturating_add(bytes(slot));
        }
        retain
    });
    released
}

/// Select an idle matching slot; otherwise retire idle mismatches and allocate
/// only within both limits. Busy slots are never overwritten or evicted.
pub(super) fn take<T>(
    slots: &mut Vec<Arc<T>>,
    byte_cap: u64,
    needed: u64,
    matches: impl Fn(&T) -> bool,
    bytes: impl Fn(&T) -> u64,
    make: impl FnOnce() -> Option<T>,
) -> Option<Arc<T>> {
    if let Some(slot) = slots
        .iter()
        .find(|s| Arc::strong_count(s) == 1 && matches(s))
    {
        return Some(slot.clone());
    }
    slots.retain(|slot| Arc::strong_count(slot) != 1);
    let held = slots
        .iter()
        .fold(0u64, |sum, slot| sum.saturating_add(bytes(slot)));
    // A single oversized frame is allowed alone, never an unbounded ring.
    if slots.len() >= MAX_SLOTS || (!slots.is_empty() && held.saturating_add(needed) > byte_cap) {
        return None;
    }
    let made = Arc::new(make()?);
    slots.push(made.clone());
    Some(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take_frame(
        slots: &mut Vec<Arc<(u32, u64)>>,
        key: u32,
        cap: u64,
        size: u64,
    ) -> Option<Arc<(u32, u64)>> {
        take(
            slots,
            cap,
            size,
            |s| s.0 == key,
            |s| s.1,
            || Some((key, size)),
        )
    }

    #[test]
    fn gpu_and_present_owners_prevent_reuse() {
        let mut slots = Vec::new();
        let first = take_frame(&mut slots, 1, 100, 30).unwrap();
        let present = first.clone();
        let second = take_frame(&mut slots, 1, 100, 30).unwrap();
        assert!(!Arc::ptr_eq(&first, &second));
        drop(first);
        let third = take_frame(&mut slots, 1, 100, 30).unwrap();
        assert!(!Arc::ptr_eq(&present, &third));
        let address = Arc::as_ptr(&present);
        drop(present);
        let reused = take_frame(&mut slots, 1, 100, 30).unwrap();
        assert_eq!(Arc::as_ptr(&reused), address);
        assert_eq!(slots.len(), 3);
    }

    #[test]
    fn saturation_skips_capture_without_overwriting_or_growing() {
        let mut slots = Vec::new();
        let busy: Vec<_> = (0..MAX_SLOTS)
            .map(|_| take_frame(&mut slots, 1, 1000, 1).unwrap())
            .collect();
        assert!(take_frame(&mut slots, 1, 1000, 1).is_none());
        assert_eq!(slots.len(), MAX_SLOTS);
        assert!(busy.iter().all(|s| **s == (1, 1)));
        drop(busy);
        assert!(take_frame(&mut slots, 1, 1000, 1).is_some());
    }

    #[test]
    fn resize_discards_only_idle_old_dimensions_and_respects_bytes() {
        let mut slots = Vec::new();
        let old = take_frame(&mut slots, 1, 100, 60).unwrap();
        assert!(take_frame(&mut slots, 2, 100, 60).is_none());
        drop(old);
        let resized = take_frame(&mut slots, 2, 100, 60).unwrap();
        assert_eq!(*resized, (2, 60));
        assert_eq!(slots.len(), 1);
        assert!(take_frame(&mut slots, 2, 100, 60).is_none());
        drop(resized);
        let large = take_frame(&mut slots, 3, 100, 200).unwrap();
        assert_eq!(*large, (3, 200));
        assert!(take_frame(&mut slots, 3, 100, 200).is_none());
    }

    #[test]
    fn allocation_failure_leaves_busy_owners_intact() {
        let mut slots = Vec::new();
        let old = take_frame(&mut slots, 1, 100, 20).unwrap();
        assert!(take(&mut slots, 100, 20, |_| false, |s| s.1, || None).is_none());
        assert!(Arc::ptr_eq(&old, &slots[0]));
    }

    #[test]
    fn pressure_reclaims_only_idle_duplicates_and_preserves_a_ready_input() {
        let mut slots = Vec::new();
        let busy = take_frame(&mut slots, 1, 1000, 20).unwrap();
        let first = take_frame(&mut slots, 1, 1000, 20).unwrap();
        let last = take_frame(&mut slots, 1, 1000, 20).unwrap();
        drop(first);
        let last_address = Arc::as_ptr(&last);
        drop(last);
        assert_eq!(trim(&mut slots, |s| s.1), 20);
        assert_eq!(slots.len(), 2);
        assert!(slots.iter().any(|s| Arc::ptr_eq(s, &busy)));
        let ready = take_frame(&mut slots, 1, 1000, 20).unwrap();
        assert_eq!(Arc::as_ptr(&ready), last_address);
        assert_eq!(trim(&mut slots, |s| s.1), 0);
    }

    #[test]
    fn pressure_never_changes_the_size_or_data_of_busy_frames() {
        let mut slots = Vec::new();
        let busy: Vec<_> = (0..MAX_SLOTS)
            .map(|_| take_frame(&mut slots, 1, 1000, 20).unwrap())
            .collect();
        assert_eq!(trim(&mut slots, |s| s.1), 0);
        assert_eq!(slots.len(), MAX_SLOTS);
        assert!(busy.iter().all(|s| **s == (1, 20)));
    }
}
