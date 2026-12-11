use super::*;

#[repr(C)]
struct Dummy {
    object: Object,
    dropped: Arc<AtomicBool>,
}
impl Drop for Dummy {
    fn drop(&mut self) {
        self.dropped.store(true, Release);
    }
}
extern "system" fn release_dummy(this: This) -> u32 {
    object::release_boxed::<Dummy>(this)
}
static DUMMY: Table<8> = {
    let mut table = object::missing_table::<{ object::PIPELINE }, 8>();
    table[1] = object::add_ref as *const ();
    table[2] = release_dummy as *const ();
    Table(table)
};
fn dummy() -> (This, Arc<AtomicBool>) {
    let dropped = Arc::new(AtomicBool::new(false));
    let ptr = Box::into_raw(Box::new(Dummy {
        object: Object::new(&DUMMY),
        dropped: dropped.clone(),
    }))
    .cast_const()
    .cast();
    object::add_ref(ptr);
    (ptr, dropped)
}
fn recording() -> Front {
    let mut f = Front::default();
    f.recording = Some(Arc::new(Recording::new(0)));
    f
}

#[test]
fn pins_survive_chunk_handoff_and_release_when_abandoned() {
    let (ptr, dropped) = dummy();
    let mut f = recording();
    f.retain(ptr);
    f.retain(ptr);
    assert_eq!(f.chunk.refs.len(), 1);
    let chunk = std::mem::take(&mut f.chunk);
    held(&f.recording.as_ref().unwrap().inner)
        .chunks
        .push_back(chunk);
    assert_eq!(release_dummy(ptr), 1);
    assert!(!dropped.load(Acquire));
    f.leave();
    assert!(dropped.load(Acquire));
}

#[test]
fn closed_front_does_not_pin_and_still_owns_uploads() {
    let (ptr, dropped) = dummy();
    let mut list = super::super::boxed(0, std::ptr::null(), Made::Front);
    list.thin.closed = true;
    list.thin.retain(ptr);
    assert!(list.thin.chunk.refs.is_empty());
    let this = std::ptr::from_ref(&*list).cast();
    let data = allocate_upload(this, 100, 256);
    assert!(!data.is_null());
    assert_eq!(data as usize % 256, 0);
    assert_eq!(list.thin.unrecorded.len(), 1);
    assert!(list.thin.chunk.words.is_empty());
    release_dummy(ptr);
    assert!(dropped.load(Acquire));
}

#[test]
fn copied_targets_pin_the_resource_even_when_descriptor_is_overwritten() {
    let (ptr, dropped) = dummy();
    let mut slot = [0u64; 16];
    let handle = slot.as_mut_ptr() as u64;
    crate::descriptor::create_rtv(std::ptr::null(), ptr, std::ptr::null(), handle);
    let mut f = recording();
    let snapshot = record(&mut f, handle);
    slot.fill(0);
    assert_eq!(release_dummy(ptr), 1);
    assert!(!dropped.load(Acquire));
    // SAFETY: snapshot has an entire RtvRecord and was copied from one above.
    let copied = unsafe {
        snapshot
            .as_ptr()
            .cast::<crate::descriptor::RtvRecord>()
            .read_unaligned()
    };
    assert_eq!(copied.resource, ptr);
    f.leave();
    assert!(dropped.load(Acquire));
}

#[test]
fn immediate_arguments_are_copied_and_uploads_have_owned_storage() {
    let mut f = recording();
    let mut values = [3u32, 5, 7];
    f.put_with(
        COMPUTE_CONSTANTS,
        &[2, 3],
        &[bytes_of(values.as_ptr(), values.len())],
    );
    values.fill(0);
    assert_eq!(&f.chunk.words[1..3], &[2, 3]);
    let copied = bytes_of(f.chunk.words[3..].as_ptr(), 2);
    assert_eq!(
        &copied[..12],
        &[3u32.to_le_bytes(), 5u32.to_le_bytes(), 7u32.to_le_bytes()].concat()
    );
    f.chunk.uploads.push(Some(Upload(vec![42; 64], 0, 64)));
    f.leave();
    assert!(f.chunk.uploads.is_empty());
}

#[test]
fn every_recording_method_is_deferred_or_explicitly_synchronous() {
    let kept = [
        super::super::list_query as *const (),
        super::super::list_release as *const (),
        object::parent_device as *const (),
        super::super::list_type as *const (),
        super::super::ignored_state as *const (),
        super::super::driver_hint as *const (),
        super::super::insert_timing_marker as *const (),
    ];
    let missing = object::d3d12_object(object::missing_table::<LIST, 160>());
    for newer in [false, true] {
        let plain = super::super::list_table(newer);
        let deferred = table(newer);
        for slot in 0..160 {
            if plain[slot] == missing[slot] || kept.contains(&plain[slot]) {
                continue;
            }
            assert_ne!(
                plain[slot], deferred[slot],
                "unhandled slot {slot}, newer={newer}"
            );
        }
    }
}

#[test]
fn a_rewrite_blocks_only_the_tables_it_touches() {
    assert!(!REWRITING.get());
    REWRITING.set(true);
    let rewriting = Rewriting(std::marker::PhantomData);
    will_write(17);
    will_write(17);
    assert!(LOCKS[17].iter().all(|s| s.0.try_read().is_err()));
    assert!(LOCKS[18].iter().all(|s| s.0.try_read().is_ok()));
    drop(rewriting);
    assert!(LOCKS[17].iter().all(|s| s.0.try_read().is_ok()));
    assert!(!REWRITING.get());
}

#[test]
fn replay_preserves_constants_and_pins_until_native_list_reclamation() {
    let (host, _) = crate::host::pix_test_support::mock_host_list();
    let mut back = super::super::boxed(0, std::ptr::null(), Made::Front);
    back.object = Object::new(&LIST_FUNCTIONS);
    back.host = Some(host);
    let mut f = recording();
    f.put_with(
        COMPUTE_CONSTANTS,
        &[2 | (3u64 << 32), 2],
        &[bytes_of([11u32, 13].as_ptr(), 2)],
    );
    f.put(CLOSE, &[]);
    let (ptr, dropped) = dummy();
    f.retain(ptr);
    release_dummy(ptr);
    let r = f.recording.take().unwrap();
    {
        let mut inner = held(&r.inner);
        inner.chunks.push_back(std::mem::take(&mut f.chunk));
        inner.back = Box::into_raw(back) as usize;
        r.runner.store(RUNNING, Release);
    }
    r.run();
    assert!(r.done());
    // SAFETY: completed translation; the test still owns its back list.
    let native = unsafe { &*r.back().cast::<List>() };
    assert_eq!(
        held(&native.state).test_constants(true, 2),
        Some(&[0, 0, 0, 11, 13][..])
    );
    assert!(
        !dropped.load(Acquire),
        "translation completion must not end the GPU lifetime"
    );
    let mut inner = held(&r.inner);
    // Take the mock out of the production back-list pool before dropping it.
    let back = inner.back;
    inner.back = 0;
    drop(inner);
    // SAFETY: this test has exclusive ownership of the unsubmitted mock list.
    unsafe { drop(Box::from_raw(back as *mut List)) };
    assert!(dropped.load(Acquire));
    assert_eq!(r.translated.load(Acquire), 1);
}

#[test]
fn colliding_recent_slots_still_acquire_only_one_reference_per_object() {
    let objects: Vec<_> = (0..96).map(|_| dummy()).collect();
    let mut f = recording();
    for _ in 0..4 {
        for &(ptr, _) in &objects {
            f.retain(ptr);
        }
    }
    assert_eq!(f.chunk.refs.len(), objects.len());
    assert_eq!(f.pinned.len(), objects.len());
    for &(ptr, ref dropped) in &objects {
        assert_eq!(release_dummy(ptr), 1);
        assert!(!dropped.load(Acquire));
    }
    f.leave();
    assert!(objects.iter().all(|(_, dropped)| dropped.load(Acquire)));
}

#[test]
fn a_recording_has_one_runner_even_with_concurrent_submitters() {
    let r = Arc::new(Recording::new(0));
    r.runner.store(QUEUED, Release);
    let barrier = std::sync::Barrier::new(16);
    let claims = std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..16)
            .map(|_| {
                let (r, barrier) = (&r, &barrier);
                scope.spawn(move || {
                    barrier.wait();
                    usize::from(r.claim())
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).sum::<usize>()
    });
    assert_eq!(claims, 1);
    assert_eq!(r.runner.load(Acquire), RUNNING);
}

#[test]
fn barrier_groups_copy_all_immediate_headers_and_records_without_heap_metadata() {
    let mut list = super::super::boxed(0, std::ptr::null(), Made::Front);
    list.thin = recording();
    let this = std::ptr::from_ref(&*list).cast();
    let mut records = [7u32, 11, 13, 17];
    let groups = [Group {
        kind: 0,
        count: 1,
        records: records.as_ptr().cast(),
    }];
    barrier_groups(this, 1, groups.as_ptr().cast());
    records.fill(0);
    let words = &list.thin.chunk.words;
    assert_eq!(words[0] & 0xffff, BARRIER_GROUPS);
    assert_eq!(&words[1..4], &[1, 1, 1u64 << 32]);
    assert_eq!(&words[4..], &[7 | 11u64 << 32, 13 | 17u64 << 32]);
}

#[test]
fn recycled_streams_release_abandoned_ownership_before_pooling_storage() {
    let (ptr, dropped) = dummy();
    let mut f = recording();
    f.retain(ptr);
    f.chunk.words.extend_from_slice(&[1, 2, 3]);
    f.chunk.uploads.push(Some(Upload(vec![9; 1024], 0, 1024)));
    release_dummy(ptr);
    give_chunk(std::mem::take(&mut f.chunk));
    assert!(dropped.load(Acquire));
    let chunk = take_chunk();
    assert!(chunk.words.is_empty());
    assert!(chunk.refs.is_empty());
    assert!(chunk.uploads.is_empty());
    give_chunk(chunk);
}

#[test]
fn dropping_a_later_native_part_cannot_release_an_earlier_parts_pins() {
    let mut back = super::super::boxed(0, std::ptr::null(), Made::Front);
    back.object = Object::new(&LIST_FUNCTIONS);
    back.host = Some(crate::host::pix_test_support::mock_host_list().0);
    back.earlier.push(Part {
        waits: Vec::new(),
        host: crate::host::pix_test_support::mock_host_list().0,
    });
    let (ptr, dropped) = dummy();
    let mut f = recording();
    f.retain(ptr);
    f.put(CLOSE, &[]);
    release_dummy(ptr);
    let r = f.recording.take().unwrap();
    {
        let mut inner = held(&r.inner);
        inner.back = Box::into_raw(back) as usize;
        inner.chunks.push_back(std::mem::take(&mut f.chunk));
    }
    r.runner.store(RUNNING, Release);
    r.run();
    let raw = {
        let mut inner = held(&r.inner);
        std::mem::take(&mut inner.back)
    };
    // SAFETY: exclusive ownership of this unsubmitted mock list.
    let mut native = unsafe { Box::from_raw(raw as *mut List) };
    let earlier = native.earlier.pop().unwrap();
    drop(native);
    assert!(
        !dropped.load(Acquire),
        "the independently retained earlier submission still owns its objects"
    );
    drop(earlier);
    assert!(dropped.load(Acquire));
}
