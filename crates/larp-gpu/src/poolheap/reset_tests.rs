use super::*;

#[test]
fn failed_placement_tag_rolls_back_the_heap_hold() {
    let mut cleared = false;
    let result = hold_with(
        |_| Ok(()),
        |_| cleared = true,
        |_, _, _| {
            Err(windows::core::Error::from(
                windows::Win32::Foundation::E_OUTOFMEMORY,
            ))
        },
        42,
    );
    assert!(!result);
    assert!(cleared);
    assert!(hold_with(
        |_| Ok(()),
        |_| panic!("successful tag must keep its heap"),
        |_, _, _| Ok(()),
        42
    ));
}

#[test]
fn delayed_eviction_preserves_the_new_pool_at_a_reused_address() {
    let mut state = State::default();
    let range = (0x5000_0000, 0x5010_0000);
    for generation in [1, 2] {
        state.layouts.push(Layout {
            range,
            placement: generation,
            heaps: Vec::new(),
            places: HashMap::new(),
        });
        state.refused.push((range.0, range.1, generation));
        state.members.insert(
            range.0 + generation as usize * 0x1000,
            Member {
                object: generation as usize,
                end: range.1,
                placement: generation,
                desc: D3D12_RESOURCE_DESC::default(),
                casts: Box::new([]),
            },
        );
    }
    assert!(evict_state_range(&mut state, range.0, range.1, 1));
    assert_eq!(state.layouts.len(), 1);
    assert_eq!(state.layouts[0].placement, 2);
    assert_eq!(state.refused, [(range.0, range.1, 2)]);
    assert_eq!(state.members.len(), 1);
    assert_eq!(state.members.values().next().unwrap().placement, 2);
}

#[test]
fn failed_migration_retries_without_another_reset_and_preserves_newer_work() {
    let pending = AtomicU64::new(2);
    let after = AtomicU64::new(0);
    let shift = AtomicU64::new(0);
    assert_eq!(take_stale_from(&pending, &after, 1000), 2);
    requeue_stale_into(&pending, &after, &shift, 2, 1000);
    assert_eq!(take_stale_from(&pending, &after, 1249), 0);
    assert_eq!(take_stale_from(&pending, &after, 1250), 2);
    pending.store(4, Relaxed);
    requeue_stale_into(&pending, &after, &shift, 2, 1250);
    assert_eq!(take_stale_from(&pending, &after, 1749), 0);
    assert_eq!(take_stale_from(&pending, &after, 1750), 4);
    for _ in 0..10 {
        requeue_stale_into(&pending, &after, &shift, 4, 2000);
    }
    assert_eq!(
        after.load(Relaxed),
        10_000,
        "backoff is capped at 8 seconds"
    );
}
