use super::*;

#[test]
fn absent_camera_hook_rejects_a_toggle_before_persistence_or_runtime_publication() {
    let mut s = test_state(Default::default());
    let camera = s
        .opts
        .iter()
        .position(|o| o.def.target == Target::FirstPerson)
        .unwrap();
    assert!(!crate::firstperson::available());
    menu::change(&mut s, camera, Some(1));
    assert!(s.opts[camera].wanted.is_none());
    assert!(s.opts[camera].running.is_none());
    assert!(s.menu.note.as_deref().unwrap().contains("Unavailable"));
}

#[test]
fn every_title_choice_writes_only_its_registered_bytes_and_reads_back() {
    for def in SETTINGS
        .iter()
        .filter(|d| matches!(d.target, Target::Field { .. }))
    {
        let Target::Field { at, kind } = def.target else {
            unreachable!()
        };
        let width = if kind == Kind::Bool { 1 } else { 4 };
        for choice in def.choices {
            let mut block = [0xa5u8; BLOCK_SIZE];
            // SAFETY: this test owns the complete registered settings block.
            unsafe { put(block.as_mut_ptr(), def.target, choice.value) };
            let got = unsafe { get(block.as_ptr(), def.target) }.unwrap();
            assert!(
                (got - choice.value).abs() < 1e-5,
                "{} {}",
                def.key,
                choice.text
            );
            assert!(
                block[..at]
                    .iter()
                    .chain(&block[at + width..])
                    .all(|b| *b == 0xa5),
                "{} overwrote a neighboring setting",
                def.key
            );
        }
    }
}

#[repr(C, align(16))]
struct Manager {
    vtable: usize,
    pending: u8,
    restart: u8,
    current: [u8; BLOCK_SIZE],
    received: [u8; BLOCK_SIZE],
    calls: usize,
}

extern "system" fn no_change(manager: usize, copy: usize) -> u8 {
    // SAFETY: this test's manager and the synchronous hand-over copy.
    let manager = unsafe { &mut *(manager as *mut Manager) };
    unsafe {
        std::ptr::copy_nonoverlapping(copy as *const u8, manager.received.as_mut_ptr(), BLOCK_SIZE)
    };
    manager.calls += 1;
    0
}

#[test]
fn title_thread_handover_covers_busy_manager_noop_set_lod_transitions_and_reset() {
    let _globals = test_globals();
    let previous = state().take();
    let previous_queued = QUEUED.swap(false, Ordering::AcqRel);
    let previous_want = LOD_WANT.swap(0, Ordering::AcqRel);
    let mut held_lod = 1.0f32.to_bits();
    let previous_at = LOD_SCALE_AT.swap(&mut held_lod as *mut u32 as usize, Ordering::AcqRel);
    let vtable = [no_change as *const () as usize];
    let mut manager = Manager {
        vtable: vtable.as_ptr() as usize,
        pending: 0,
        restart: 0,
        current: [0; BLOCK_SIZE],
        received: [0; BLOCK_SIZE],
        calls: 0,
    };
    let hook =
        larp_game::hooks::hooks("b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93")
            .unwrap()
            .settings
            .unwrap();
    let table = Box::leak(Box::new(SettingsManager {
        current_at: std::mem::offset_of!(Manager, current),
        pending_flag_at: std::mem::offset_of!(Manager, pending),
        restart_flag_at: std::mem::offset_of!(Manager, restart),
        set_slot: 0,
        ..hook
    }));
    let mut s = test_state(Default::default());
    s.manager = Some(table);
    s.live = true;
    let lod = s
        .opts
        .iter()
        .position(|o| o.def.key == "object_detail_distance")
        .unwrap();
    let gamma = s.opts.iter().position(|o| o.def.key == "gamma").unwrap();
    s.opts[lod].title = Some(1.0);
    s.opts[gamma].title = Some(15.0);
    *state() = Some(s);
    let address = &mut manager as *mut Manager as usize;
    for value in [Some(0.75), Some(0.5), Some(1.0), None] {
        let mut guard = state();
        let s = guard.as_mut().unwrap();
        let pick = value.map(|v| {
            s.opts[lod]
                .def
                .choices
                .iter()
                .position(|c| c.value == v)
                .unwrap()
        });
        menu::publish(s, lod, pick);
        drop(guard);
        manager.pending = 1;
        unsafe { asking(address) };
        assert!(QUEUED.load(Ordering::Acquire));
        manager.pending = 0;
        unsafe { asking(address) };
        assert!(!QUEUED.load(Ordering::Acquire));
        assert_eq!(
            LOD_WANT.load(Ordering::Acquire),
            value.map_or(0, |v| (v as f32).to_bits())
        );
        assert_eq!(
            unsafe { get(manager.received.as_ptr(), SETTINGS[lod].target) },
            Some(value.unwrap_or(1.0))
        );
    }
    assert_eq!(
        manager.calls, 4,
        "no-op set must still release/update the LOD hold"
    );
    *state() = previous;
    QUEUED.store(previous_queued, Ordering::Release);
    LOD_WANT.store(previous_want, Ordering::Release);
    LOD_SCALE_AT.store(previous_at, Ordering::Release);
}
