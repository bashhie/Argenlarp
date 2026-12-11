use super::{Picked, Picks};

#[test]
fn stale_watch_survives_full_passes_and_released_memory_names_it_incrementally() {
    let start = 0x5771_0000_2000usize;
    let watch = (start as u64 - 16, start as u64 + 32);
    let mut picks = Picks::default();
    picks.put(
        7,
        Picked {
            copy: None,
            watch,
            entry: None,
        },
    );
    picks.put(
        8,
        Picked {
            copy: None,
            watch: (watch.1, watch.1 + 32),
            entry: None,
        },
    );
    assert!(crate::regions::take(start, 16));
    for _ in 0..2 {
        assert!(picks.defer_taken(
            7,
            false,
            |from, to| crate::regions::touches_taken(from as usize, (to - from) as usize),
            |from, to| crate::shadow::has_registered(from, to - from),
            || unreachable!()
        ));
        assert_eq!(picks.slots[&7].watch, watch);
        assert_eq!(picks.views, 0);
    }
    let seq = crate::descriptor::stage::seq();
    crate::wcheap::released(start, 0);
    let changes =
        crate::descriptor::stage::changes_in(seq, crate::descriptor::stage::seq()).unwrap();
    let mut named = Vec::new();
    picks.name_changed(&mut named, changes);
    assert_eq!(named, [7]);
    assert!(!picks.defer_taken(
        7,
        false,
        |from, to| crate::regions::touches_taken(from as usize, (to - from) as usize),
        |_, _| panic!("no registration lookup after ownership was released"),
        || unreachable!()
    ));
}

#[test]
fn actively_rewritten_or_registered_slots_keep_the_normal_mirror_path() {
    let mut picks = Picks::default();
    picks.put(
        1,
        Picked {
            copy: None,
            watch: (100, 200),
            entry: None,
        },
    );
    assert!(!picks.defer_taken(
        1,
        true,
        |_, _| unreachable!(),
        |_, _| unreachable!(),
        || unreachable!()
    ));
    assert!(!picks.defer_taken(
        1,
        false,
        |_, _| false,
        |_, _| unreachable!(),
        || unreachable!()
    ));
    assert!(!picks.defer_taken(1, false, |_, _| true, |_, _| true, || unreachable!()));
    picks.put(
        2,
        Picked {
            copy: None,
            watch: (100, 200),
            entry: Some(4),
        },
    );
    assert!(!picks.defer_taken(2, false, |_, _| true, |_, _| false, || false));
    assert!(picks.defer_taken(2, false, |_, _| true, |_, _| false, || true));
}
