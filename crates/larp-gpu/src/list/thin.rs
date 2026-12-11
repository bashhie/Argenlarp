//! Deferred recording adapted from VODKA v0.5.2 `list/thin.rs` (9ce1d887,
//! skuza-oss/vodka, GPL-3.0-or-later), itself based on ReVictory's thin lists.
//!
//! Title calls copy their immediate arguments into chunks. Workers translate
//! different recordings concurrently; a submitter can claim queued recordings.
//! COM references and uploads are owned, including on abandonment. References
//! move to the native list and survive GPU completion, not just translation.
//! Experimental: build `deferred-lists` and set `LARP_DEFER_LISTS=1`.

use super::*;
use crate::draw::{IndexView, VertexView};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::D3D12_VIEWPORT;

const CHUNK: usize = 384;
const MOST_THREADS: usize = 8;
const READY_MOST: usize = 256;
const CHUNKS_PER_TURN: usize = 4;
const PENDING_MOST: usize = 1 << 20;
const IDLE: u8 = 0;
const QUEUED: u8 = 1;
const RUNNING: u8 = 2;
static PROFILE: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn on() -> bool {
    if !cfg!(feature = "deferred-lists") {
        return false;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let enabled = std::env::var("LARP_DEFER_LISTS")
            .is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"));
        if !enabled || crate::host::host().is_none() {
            return false;
        }
        let n = (std::thread::available_parallelism().map_or(4, |n| n.get()) / 2)
            .clamp(1, MOST_THREADS);
        let mut started = 0;
        for i in 0..n {
            let worker = std::thread::Builder::new()
                .name(format!("larp-list-{i}"))
                .spawn(move || {
                    SHARD.set(i);
                    loop {
                        let recording = {
                            let mut ready = held(&READY);
                            loop {
                                if let Some(r) = ready.pop_front() {
                                    break r;
                                }
                                ready = WORK.wait(ready).unwrap_or_else(|e| e.into_inner());
                            }
                        };
                        if recording.claim() {
                            recording.run_guarded();
                        }
                    }
                });
            match worker {
                Ok(_) => started += 1,
                Err(e) => tracing::warn!(error = %e, "deferred lists: worker not started"),
            }
        }
        if started == 0 {
            tracing::warn!("deferred lists: no workers; using immediate recording");
            return false;
        }
        tracing::info!(
            threads = started,
            "experimental deferred command recording enabled"
        );
        true
    })
}

/// A retained guest COM interface. Its actual vtable is used, including custom
/// resource/heap Release implementations; integer GPU addresses never enter it.
struct ComRef(usize);
impl Drop for ComRef {
    fn drop(&mut self) {
        // SAFETY: this reference was acquired from a live interface in retain().
        let ptr = self.0 as This;
        let release: extern "system" fn(This) -> u32 =
            unsafe { std::mem::transmute(*(*ptr).table().add(2)) };
        release(ptr);
    }
}

struct Upload(Vec<u8>, u64, u64);
#[derive(Default)]
struct Chunk {
    words: Vec<u64>,
    refs: Vec<ComRef>,
    uploads: Vec<Option<Upload>>,
}

#[derive(Default)]
pub(super) struct Front {
    recording: Option<Arc<Recording>>,
    chunk: Chunk,
    recent: [usize; 32],
    pinned: HashSet<usize>,
    closed: bool,
    submitted: bool,
    unrecorded: Vec<Vec<u8>>,
}

impl Drop for Front {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Front {
    fn retain(&mut self, ptr: This) {
        if ptr.is_null() || self.closed || self.recording.is_none() {
            return;
        }
        let address = ptr as usize;
        let slot = address.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (usize::BITS - 5);
        if self.recent[slot] == address {
            return;
        }
        self.recent[slot] = address;
        if !self.pinned.insert(address) {
            return;
        }
        // SAFETY: a live COM interface supplied for this recording call.
        let add_ref: extern "system" fn(This) -> u32 =
            unsafe { std::mem::transmute(*(*ptr).table().add(1)) };
        add_ref(ptr);
        self.chunk.refs.push(ComRef(address));
    }

    fn leave(&mut self) {
        if let Some(recording) = self.recording.take()
            && !self.submitted
        {
            recording.abandoned.store(true, Release);
        }
        give_chunk(std::mem::take(&mut self.chunk));
        self.recent.fill(0);
        self.pinned.clear();
    }

    pub(super) fn begin(&mut self, kind: u32, pipeline: This) {
        self.leave();
        self.recording = Some(Arc::new(Recording::new(kind)));
        self.unrecorded.clear();
        self.closed = false;
        self.submitted = false;
        self.chunk = take_chunk();
        self.retain(pipeline);
        self.put(RESET, &[pipeline as u64]);
    }

    fn put(&mut self, op: u64, args: &[u64]) {
        self.put_with(op, args, &[]);
    }

    fn put_with(&mut self, op: u64, args: &[u64], blobs: &[&[u8]]) {
        if self.closed || self.recording.is_none() {
            return;
        }
        let words = &mut self.chunk.words;
        let at = words.len();
        words.push(0);
        words.extend_from_slice(args);
        for blob in blobs {
            let from = words.len();
            words.resize(from + blob.len().div_ceil(8), 0);
            // SAFETY: the newly reserved words contain this many bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    blob.as_ptr(),
                    words.as_mut_ptr().add(from).cast(),
                    blob.len(),
                )
            };
        }
        words[at] = op | ((words.len() - at - 1) as u64) << 16;
        if words.len() >= CHUNK {
            self.hand_over();
        }
    }

    fn hand_over(&mut self) {
        if self.chunk.words.is_empty() {
            return;
        }
        let Some(recording) = &self.recording else {
            return;
        };
        let mut chunk = take_chunk();
        std::mem::swap(&mut chunk, &mut self.chunk);
        let (schedule, pressure) = {
            let mut inner = held(&recording.inner);
            inner.pending_bytes = inner.pending_bytes.saturating_add(chunk.words.len() * 8);
            if crate::performance::enabled() {
                PROFILE[0].fetch_add(1, Relaxed);
                PROFILE[3].fetch_max(inner.pending_bytes as u64, Relaxed);
            }
            inner.chunks.push_back(chunk);
            recording.handed.fetch_add(1, Release);
            let schedule = recording.runner.load(Relaxed) == IDLE;
            if schedule {
                recording.runner.store(QUEUED, Release);
            }
            (schedule, inner.pending_bytes >= PENDING_MOST)
        };
        if schedule && !enqueue(recording) && recording.claim() {
            // A bounded queue falls back to useful work on its producer.
            recording.run_guarded();
        }
        if pressure {
            // Bound an individual producer too, even when a worker is already
            // translating it. No inner, table or ready-queue lock is held.
            recording.wait(false);
        }
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.put(CLOSE, &[]);
        self.closed = true;
        self.hand_over();
    }
}

/// Reuse words and side metadata together; large one-off arguments are freed.
static CHUNKS: Mutex<(Vec<Chunk>, usize)> = Mutex::new((Vec::new(), 0));
fn chunk_bytes(chunk: &Chunk) -> usize {
    chunk.words.capacity() * 8
        + chunk.refs.capacity() * size_of::<ComRef>()
        + chunk.uploads.capacity() * size_of::<Option<Upload>>()
}
fn take_chunk() -> Chunk {
    let mut pool = held(&CHUNKS);
    match pool.0.pop() {
        Some(chunk) => {
            pool.1 -= chunk_bytes(&chunk);
            chunk
        }
        None => Chunk {
            words: Vec::with_capacity(CHUNK + 256),
            ..Default::default()
        },
    }
}
fn give_chunk(mut chunk: Chunk) {
    // Guest Release may reenter list destruction. Do it before taking the pool.
    chunk.refs.clear();
    chunk.uploads.clear();
    chunk.words.clear();
    let bytes = chunk_bytes(&chunk);
    let mut pool = held(&CHUNKS);
    if pool.0.len() < 1024 && bytes <= CHUNK * 16 * 8 && pool.1 + bytes <= 8 << 20 {
        pool.1 += bytes;
        pool.0.push(chunk);
    }
}

static READY: Mutex<VecDeque<Arc<Recording>>> = Mutex::new(VecDeque::new());
static WORK: Condvar = Condvar::new();
static BACKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn enqueue(recording: &Arc<Recording>) -> bool {
    let mut stale = Vec::new();
    let mut ready = held(&READY);
    if ready.len() >= READY_MOST {
        // A submitter can claim a token without removing its queue entry.
        // Prune these bounded stale entries only on saturation.
        for _ in 0..ready.len() {
            let r = ready
                .pop_front()
                .expect("bounded by the original queue length");
            if r.runner.load(Acquire) == QUEUED {
                ready.push_back(r);
            } else {
                stale.push(r);
            }
        }
    }
    let queued = ready.len() < READY_MOST;
    if queued {
        ready.push_back(recording.clone());
    }
    drop(ready);
    // An obsolete token may be the last owner of a native list and its guest
    // pins. No COM Release or driver destruction under the scheduler lock.
    drop(stale);
    if queued {
        WORK.notify_one();
    }
    queued
}

struct Recording {
    kind: u32,
    inner: Mutex<Inner>,
    done: AtomicBool,
    abandoned: AtomicBool,
    handed: AtomicU64,
    translated: AtomicU64,
    runner: AtomicU8,
    moved: Condvar,
}
#[derive(Default)]
struct Inner {
    chunks: VecDeque<Chunk>,
    refs: Vec<ComRef>,
    pending_bytes: usize,
    back: usize,
    closed: bool,
}

impl Recording {
    fn new(kind: u32) -> Self {
        Self {
            kind,
            inner: Mutex::default(),
            done: AtomicBool::new(false),
            abandoned: AtomicBool::new(false),
            handed: AtomicU64::new(0),
            translated: AtomicU64::new(0),
            runner: AtomicU8::new(IDLE),
            moved: Condvar::new(),
        }
    }
    fn done(&self) -> bool {
        self.done.load(Acquire)
    }
    fn back(&self) -> This {
        held(&self.inner).back as This
    }
    fn claim(self: &Arc<Self>) -> bool {
        let claimed = self
            .runner
            .compare_exchange(QUEUED, RUNNING, AcqRel, Acquire)
            .is_ok();
        if claimed && crate::performance::enabled() {
            PROFILE[1].fetch_add(1, Relaxed);
            if SHARD.get() == MOST_THREADS {
                PROFILE[2].fetch_add(1, Relaxed);
            }
        }
        claimed
    }
    fn wait(self: &Arc<Self>, whole: bool) {
        let target = self.handed.load(Acquire);
        let finished = || {
            if whole {
                self.done()
            } else {
                self.translated.load(Acquire) >= target
            }
        };
        while !finished() {
            if self.claim() {
                self.run_guarded();
                continue;
            }
            let inner = held(&self.inner);
            if !finished() {
                drop(
                    self.moved
                        .wait_timeout(inner, std::time::Duration::from_millis(2)),
                );
            }
        }
    }
    fn run_guarded(self: &Arc<Self>) {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run())).is_err() {
            crate::host::fail(format_args!("a deferred command translator panicked"));
        }
    }
    fn run(self: &Arc<Self>) {
        let mut turns = 0;
        loop {
            let (mut chunk, back) = {
                let mut inner = held(&self.inner);
                let Some(chunk) = inner.chunks.pop_front() else {
                    self.runner.store(IDLE, Release);
                    self.moved.notify_all();
                    return;
                };
                inner.pending_bytes = inner.pending_bytes.saturating_sub(chunk.words.len() * 8);
                if inner.back == 0 {
                    let kept = { held(&BACKS).pop() };
                    inner.back = kept.unwrap_or_else(|| {
                        Box::into_raw(super::boxed(self.kind, std::ptr::null(), Made::Back))
                            as usize
                    });
                    // SAFETY: exclusive back-list ownership for this recording.
                    unsafe { (*(inner.back as *mut List)).kind = self.kind };
                }
                (chunk, inner.back as This)
            };
            let closed = translate(back, &mut chunk, &self.abandoned);
            let mut inner = held(&self.inner);
            inner.refs.append(&mut chunk.refs);
            self.translated.fetch_add(1, Release);
            if closed {
                inner.closed = true;
                // Keep guest objects until every GPU use, including a queued
                // submission, has finished. Native list recycling releases them.
                let refs = Arc::new(std::mem::take(&mut inner.refs));
                // A wait can split this recording into independently held
                // submissions. Every part owns the pins, even if a later
                // part is abandoned while an earlier part is still in flight.
                // SAFETY: the translating thread exclusively owns this back list.
                let native = unsafe { &*back.cast::<List>() };
                for host in native
                    .earlier
                    .iter()
                    .map(|part| &part.host)
                    .chain(native.host.as_ref())
                {
                    host.hold(Box::new(refs.clone()));
                }
                self.done.store(true, Release);
                self.runner.store(IDLE, Release);
                drop(inner);
                give_chunk(chunk);
                self.moved.notify_all();
                return;
            }
            drop(inner);
            // All immediate arguments were copied by the replayed methods;
            // uploads now belong to the back list and COM pins to inner.refs.
            give_chunk(chunk);
            self.moved.notify_all();
            turns += 1;
            if turns == CHUNKS_PER_TURN {
                let inner = held(&self.inner);
                if inner.chunks.is_empty() {
                    self.runner.store(IDLE, Release);
                    return;
                }
                self.runner.store(QUEUED, Release);
                drop(inner);
                if enqueue(self) || !self.claim() {
                    return;
                }
                // Queue pressure: keep running without recursive scheduling.
                turns = 0;
            }
        }
    }
}

pub(super) fn profile(sample: &mut crate::performance::Sample) {
    for (name, value) in [
        "deferred_chunks_handed",
        "deferred_recording_claims",
        "deferred_submitter_claims",
        "deferred_recording_peak_pending_bytes",
    ]
    .into_iter()
    .zip(&PROFILE)
    {
        sample.set(name, value.load(Relaxed));
    }
    sample.optional(
        "deferred_ready_tokens",
        READY.try_lock().ok().map(|q| q.len() as u64),
    );
    sample.optional(
        "deferred_free_chunk_bytes",
        CHUNKS.try_lock().ok().map(|q| q.1 as u64),
    );
}

impl Drop for Recording {
    fn drop(&mut self) {
        let inner = self.inner.get_mut().unwrap_or_else(|e| e.into_inner());
        // Chunk owns uploads that were never replayed; dropping it is sufficient.
        for chunk in inner.chunks.drain(..) {
            give_chunk(chunk);
        }
        if inner.back != 0 {
            crate::dlssfg::discard_recording(inner.back as This);
            if !inner.closed {
                super::close(inner.back as This);
            }
            // Submitted native lists were detached (or synchronously waited
            // for). Unsubmitted recordings have no GPU readers. Return their
            // objects and descriptor ownership before caching only list shells.
            // SAFETY: this recording exclusively owns the back list now.
            let back = unsafe { &mut *(inner.back as *mut List) };
            if let Some(host) = &back.host {
                host.release();
            }
            back.state
                .get_mut()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            back.uploads
                .get_mut()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            back.earlier.clear();
            let mut backs = held(&BACKS);
            if backs.len() < 256 {
                backs.push(inner.back);
            } else {
                drop(backs);
                // SAFETY: this unshared back list was allocated with Box::into_raw.
                unsafe { drop(Box::from_raw(inner.back as *mut List)) };
            }
        }
    }
}

fn front<'a>(this: This) -> &'a mut Front {
    // SAFETY: a front list, recorded by one title thread at a time.
    unsafe { &mut (*this.cast_mut().cast::<List>()).thin }
}
fn is_front(this: This) -> bool {
    if this.is_null() {
        return false;
    }
    // SAFETY: caller supplies a live interface; only its first pointer is read.
    let table = unsafe { this.cast::<*const ()>().read() };
    table == THIN_FUNCTIONS.0.as_ptr().cast() || table == NEWER_THIN_FUNCTIONS.0.as_ptr().cast()
}
pub(super) fn for_external(this: This) -> This {
    // Eliminate even the interface-table checks from ordinary release builds.
    if !cfg!(feature = "deferred-lists") && !cfg!(test) {
        return this;
    }
    if !is_front(this) {
        return this;
    }
    let f = front(this);
    f.hand_over();
    let Some(recording) = f.recording.clone() else {
        return std::ptr::null();
    };
    recording.wait(false);
    recording.back()
}

/// Close the whole batch first, then help with queued work before sleeping on
/// an active worker. A busy first list cannot strand ready later lists.
pub(super) fn submitted(lists: &[This]) -> Vec<This> {
    let mut pending = Vec::with_capacity(lists.len());
    for &list in lists {
        if is_front(list) {
            let f = front(list);
            f.close();
            f.submitted = true;
            if let Some(r) = &f.recording {
                pending.push(r.clone());
            }
        }
    }
    loop {
        pending.retain(|r| !r.done());
        if pending.is_empty() {
            break;
        }
        let claimed = pending.iter().find(|r| r.claim());
        if let Some(r) = claimed {
            r.run_guarded();
        } else {
            let r = &pending[0];
            let inner = held(&r.inner);
            if !r.done() {
                // Reconsider the whole batch after a bounded wait: a later
                // recording can become runnable while the first is active.
                drop(
                    r.moved
                        .wait_timeout(inner, std::time::Duration::from_millis(2)),
                );
            }
        }
    }
    lists
        .iter()
        .filter_map(|&list| {
            let back = if is_front(list) {
                front(list).recording.as_ref()?.back()
            } else {
                list
            };
            (!back.is_null()).then_some(back)
        })
        .collect()
}

// A draw reads one persistent table at a time; a rewrite takes every reader
// shard of the tables it writes, in the title's existing global rewrite lock.
const TABLES: usize = 128;
#[repr(align(64))]
struct Shard(std::sync::RwLock<()>);
static LOCKS: [[Shard; MOST_THREADS + 1]; TABLES] =
    [const { [const { Shard(std::sync::RwLock::new(())) }; MOST_THREADS + 1] }; TABLES];
thread_local! {
    static SHARD: std::cell::Cell<usize> = const { std::cell::Cell::new(MOST_THREADS) };
    static REWRITING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LOCKED: std::cell::Cell<u128> = const { std::cell::Cell::new(0) };
    static HELD: std::cell::RefCell<Vec<std::sync::RwLockWriteGuard<'static, ()>>> = const { std::cell::RefCell::new(Vec::new()) };
}
pub(crate) struct Rewriting(std::marker::PhantomData<*const ()>);
impl Drop for Rewriting {
    fn drop(&mut self) {
        REWRITING.set(false);
        LOCKED.set(0);
        HELD.with_borrow_mut(Vec::clear);
    }
}
pub(super) fn drain() -> Option<Rewriting> {
    if !on() || REWRITING.get() {
        return None;
    }
    REWRITING.set(true);
    Some(Rewriting(std::marker::PhantomData))
}
pub(super) fn will_write(i: u32) {
    let table = i as usize % TABLES;
    if !REWRITING.get() || LOCKED.get() >> table & 1 != 0 {
        return;
    }
    HELD.with_borrow_mut(|held| {
        held.extend(
            LOCKS[table]
                .iter()
                .map(|s| s.0.write().unwrap_or_else(|e| e.into_inner())),
        );
    });
    LOCKED.set(LOCKED.get() | 1 << table);
}
pub(super) fn rewriting() -> bool {
    cfg!(feature = "deferred-lists") && REWRITING.get()
}
pub(super) fn reading(i: u32) -> Option<std::sync::RwLockReadGuard<'static, ()>> {
    on().then(|| {
        LOCKS[i as usize % TABLES][SHARD.get()]
            .0
            .read()
            .unwrap_or_else(|e| e.into_inner())
    })
}

trait Word: Copy {
    fn word(self) -> u64;
    fn unword(w: u64) -> Self;
    fn retain(self, _front: &mut Front) {}
}
macro_rules! words {
    ($($t:ty),*) => { $(impl Word for $t {
        fn word(self) -> u64 { self as u64 }
        fn unword(w: u64) -> Self { w as $t }
    })* };
}
words!(u8, u32, i32, u64);
impl Word for This {
    fn word(self) -> u64 {
        self as u64
    }
    fn unword(w: u64) -> Self {
        w as Self
    }
    fn retain(self, f: &mut Front) {
        f.retain(self);
    }
}
impl Word for f32 {
    fn word(self) -> u64 {
        u64::from(self.to_bits())
    }
    fn unword(w: u64) -> Self {
        f32::from_bits(w as u32)
    }
}
macro_rules! plain {
    ($($op:ident $name:ident = $was:path, ($($a:ident: $t:ty),*);)*) => {
        #[allow(clippy::upper_case_acronyms, non_camel_case_types)]
        #[repr(u64)] enum Plain { $($op),*, END }
        $(extern "system" fn $name(this: This $(, $a: $t)*) {
            let f = front(this);
            $(Word::retain($a, f);)*
            f.put(Plain::$op as u64, &[$(Word::word($a)),*]);
        })*
        fn run_plain(op: u64, list: This, w: &[u64]) -> bool {
            match op {
                $(n if n == Plain::$op as u64 => {
                    let mut words = w.iter();
                    $(let $a: $t = Word::unword(words.next().copied().unwrap_or(0));)*
                    let _ = words;
                    let _ = $was(list $(, $a)*);
                })*
                _ => return false,
            }
            true
        }
    };
}
plain! {
    TOPOLOGY topology = state::topology, (v: u32);
    STENCIL_REF stencil_ref = state::stencil_ref, (v: u32);
    DEPTH_BOUNDS depth_bounds = state::depth_bounds, (min: f32, max: f32);
    QUAD_MASK quad_mask = state::quad_mask, (mask: u64);
    COMPUTE_CONSTANT compute_constant = state::compute_constant, (slot: u32, value: u32, offset: u32);
    GRAPHICS_CONSTANT graphics_constant = state::graphics_constant, (slot: u32, value: u32, offset: u32);
    COMPUTE_VIEW compute_view = state::compute_view, (slot: u32, address: u64);
    GRAPHICS_VIEW graphics_view = state::graphics_view, (slot: u32, address: u64);
    SET_PIPELINE set_pipeline = super::set_pipeline, (pipeline: This);
    DRAW draw = state::draw, (vertices: u32, instances: u32, first: u32, first_instance: u32);
    DRAW_INDEXED draw_indexed = state::draw_indexed, (indices: u32, instances: u32, first: u32, base: i32, first_instance: u32);
    DISPATCH dispatch = state::dispatch, (x: u32, y: u32, z: u32);
    DISPATCH_X dispatch_x = super::dispatch_x, (x: u32, y: u32, z: u32, flags: u32);
    DISPATCH_MESH dispatch_mesh = state::dispatch_mesh, (x: u32, y: u32, z: u32);
    DISPATCH_MESH_X dispatch_mesh_x = state::dispatch_mesh_x, (x: u32, flags: u64, indirect: u64, payload: u64);
    COPY_BUFFER copy_buffer_region = super::copy_buffer_region, (dst: This, dst_offset: u64, src: This, src_offset: u64, len: u64);
    COPY_RESOURCE copy_resource = super::copy_resource, (dst: This, src: This);
    COPY_RESOURCE_X copy_resource_x = super::copy_resource_x, (dst: This, src: This, flags: u32);
    COPY_MEMORY copy_memory = super::copy_memory, (dst: u64, src: u64, len: u64, flags: u32);
    RESOLVE resolve = super::resolve, (dst: This, dst_sub: u32, src: This, src_sub: u32, format: u32);
    BEGIN_QUERY begin_query = super::begin_query, (heap: This, kind: u32, index: u32);
    END_QUERY end_query = super::end_query, (heap: This, kind: u32, index: u32);
    RESOLVE_QUERIES resolve_queries = super::resolve_queries, (heap: This, kind: u32, first: u32, count: u32, buffer: This, offset: u64);
    EXECUTE_INDIRECT execute_indirect = super::execute_indirect, (signature: This, max: u32, arguments: This, offset: u64, count: This, count_offset: u64);
    WRITE32 write32 = super::write32, (address: u64, value: u32, flush: u32, flags: u32);
    WRITE64 write64 = super::write64, (address: u64, value: u64, flush: u32, flags: u32);
    WAIT_VALUE wait_value = super::wait_value, (address: u64, comparison: u32, reference: u32, mask: u32, flags: u32);
    WAIT_VALUE64 wait_value64 = super::wait_value64, (address: u64, comparison: u32, reference: u64, flags: u32);
    SYNC_CACHE sync_cache = super::sync_cache, (flags: u32, control: u32, address: u64, size: u64);
    SYNC_WAIT sync_wait = super::sync_wait, (flags: u32, control: u32, address: u64, size: u64);
}
const fn after(n: u64) -> u64 {
    Plain::END as u64 + n
}
const RESET: u64 = after(0);
const CLOSE: u64 = after(1);
const UPLOAD: u64 = after(2);
const BARRIER: u64 = after(3);
const BARRIER_GROUPS: u64 = after(4);
const VIEWPORTS: u64 = after(5);
const SCISSORS: u64 = after(6);
const BLEND_FACTOR: u64 = after(7);
const HEAPS: u64 = after(8);
const COMPUTE_CONSTANTS: u64 = after(9);
const GRAPHICS_CONSTANTS: u64 = after(10);
const INDEX_BUFFER: u64 = after(11);
const VERTEX_BUFFERS: u64 = after(12);
const TARGETS: u64 = after(13);
const CLEAR_RTV: u64 = after(14);
const CLEAR_DSV: u64 = after(15);
const COPY_TEXTURE: u64 = after(16);
const TABLE: u64 = after(17);
const ROOT_VIEW: u64 = after(18);

fn bytes_of<'a, T>(items: *const T, count: usize) -> &'a [u8] {
    if items.is_null() || count == 0 {
        return &[];
    }
    // SAFETY: the title supplies count readable items through this call.
    unsafe { std::slice::from_raw_parts(items.cast(), count * size_of::<T>()) }
}
fn at<T>(w: &[u64], from: usize, count: usize) -> *const T {
    if count == 0 || from >= w.len() {
        std::ptr::null()
    } else {
        w[from..].as_ptr().cast()
    }
}
fn at_or<T>(w: &[u64], from: usize) -> *const T {
    // SAFETY: at most one past the allocation.
    unsafe { w.as_ptr().add(from.min(w.len())).cast() }
}
const RECORD: usize = size_of::<crate::descriptor::RtvRecord>().div_ceil(8);
fn record(f: &mut Front, handle: u64) -> [u64; RECORD] {
    let mut words = [0u64; RECORD];
    if handle != 0 {
        if let Some(record) =
            crate::descriptor::rtv_record(handle).or_else(|| crate::descriptor::dsv_record(handle))
        {
            f.retain(record.resource);
        }
        // SAFETY: a readable descriptor record; the copied resource is pinned above.
        unsafe {
            std::ptr::copy_nonoverlapping(
                handle as *const u8,
                words.as_mut_ptr().cast(),
                size_of::<crate::descriptor::RtvRecord>(),
            )
        };
    }
    words
}
extern "system" fn list_close(this: This) -> HRESULT {
    front(this).close();
    S_OK
}
extern "system" fn list_reset(this: This, allocator: This, pipeline: This) -> HRESULT {
    if allocator.is_null() {
        return E_INVALIDARG;
    }
    crate::dlssfg::discard_recording(for_external(this));
    // SAFETY: a live title list, exclusively being reset.
    let kind = unsafe { (*this.cast::<List>()).kind };
    front(this).begin(kind, pipeline);
    S_OK
}
extern "system" fn list_reset_x(
    this: This,
    allocator: This,
    pipeline: This,
    _flags: u32,
) -> HRESULT {
    list_reset(this, allocator, pipeline)
}
extern "system" fn allocate_upload(this: This, size: u32, alignment: u32) -> *mut u8 {
    let align = (alignment as usize).max(16);
    if !align.is_power_of_two() {
        return std::ptr::null_mut();
    }
    let Some(len) = (size as usize).checked_add(align) else {
        return std::ptr::null_mut();
    };
    let f = front(this);
    let mut block = vec![0u8; len];
    let start = block.as_mut_ptr();
    // SAFETY: offset below align; size writable bytes remain in the block.
    let place = unsafe { start.add(start.align_offset(align)) };
    if f.closed || f.recording.is_none() {
        f.unrecorded.push(block);
    } else {
        let index = f.chunk.uploads.len();
        f.chunk
            .uploads
            .push(Some(Upload(block, place as u64, u64::from(size))));
        f.put(UPLOAD, &[index as u64]);
    }
    place
}
extern "system" fn barrier(this: This, count: u32, barriers: *const Barrier) -> u32 {
    if !barriers.is_null() {
        let f = front(this);
        // SAFETY: the caller's count readable barriers.
        for b in unsafe { std::slice::from_raw_parts(barriers, count as usize) } {
            f.retain(b.first);
            if b.kind == 1 {
                f.retain(b.second as This);
            }
        }
        f.put_with(
            BARRIER,
            &[u64::from(count)],
            &[bytes_of(barriers, count as usize)],
        );
    }
    0
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Group {
    kind: u32,
    count: u32,
    records: *const u8,
}
fn group_record_size(kind: u32) -> Option<usize> {
    match kind {
        0 => Some(16),
        1 => Some(64),
        2 => Some(40),
        _ => None,
    }
}
extern "system" fn barrier_groups(this: This, count: u32, groups: *const u8) {
    let f = front(this);
    if groups.is_null() || count == 0 || count > 256 {
        f.put(BARRIER_GROUPS, &[u64::from(count), 0]);
        return;
    }
    // SAFETY: caller supplies count groups.
    let gs = unsafe { std::slice::from_raw_parts(groups.cast::<Group>(), count as usize) };
    if !gs.iter().all(|g| {
        group_record_size(g.kind).is_some()
            && (g.count == 0 || (!g.records.is_null() && g.count <= 1024))
    }) {
        f.put(BARRIER_GROUPS, &[u64::from(count), 0]);
        return;
    }
    let mut heads = [0u64; 258];
    let mut blobs = [&[][..]; 256];
    heads[..2].copy_from_slice(&[u64::from(count), 1]);
    for (i, g) in gs.iter().enumerate() {
        heads[2 + i] = u64::from(g.kind) | u64::from(g.count) << 32;
        let size = group_record_size(g.kind).unwrap();
        let bytes = bytes_of(g.records, size * g.count as usize);
        if let Some(offset) = match g.kind {
            1 => Some(24),
            2 => Some(16),
            _ => None,
        } {
            for r in bytes.chunks_exact(size) {
                let ptr = usize::from_ne_bytes(
                    r[offset..offset + size_of::<usize>()].try_into().unwrap(),
                );
                f.retain(ptr as This);
            }
        }
        blobs[i] = bytes;
    }
    f.put_with(BARRIER_GROUPS, &heads[..2 + gs.len()], &blobs[..gs.len()]);
}
extern "system" fn viewports(this: This, count: u32, items: *const D3D12_VIEWPORT) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(
        VIEWPORTS,
        &[u64::from(count)],
        &[bytes_of(items, count as usize)],
    );
}
extern "system" fn scissors(this: This, count: u32, items: *const RECT) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(
        SCISSORS,
        &[u64::from(count)],
        &[bytes_of(items, count as usize)],
    );
}
extern "system" fn blend_factor(this: This, factor: *const [f32; 4]) {
    front(this).put_with(
        BLEND_FACTOR,
        &[u64::from(!factor.is_null())],
        &[bytes_of(factor, usize::from(!factor.is_null()))],
    );
}
extern "system" fn heaps(this: This, count: u32, items: *const This) {
    let count = if items.is_null() { 0 } else { count };
    let f = front(this);
    if count > 0 {
        // SAFETY: count readable interface pointers supplied by the title.
        for &heap in unsafe { std::slice::from_raw_parts(items, count as usize) } {
            f.retain(heap);
        }
    }
    f.put_with(
        HEAPS,
        &[u64::from(count)],
        &[bytes_of(items, count as usize)],
    );
}
fn constants(this: This, op: u64, slot: u32, count: u32, values: *const u32, offset: u32) {
    let count = if values.is_null() { 0 } else { count };
    front(this).put_with(
        op,
        &[u64::from(slot) | u64::from(offset) << 32, u64::from(count)],
        &[bytes_of(values, count as usize)],
    );
}
extern "system" fn compute_constants(
    this: This,
    slot: u32,
    count: u32,
    values: *const u32,
    offset: u32,
) {
    constants(this, COMPUTE_CONSTANTS, slot, count, values, offset);
}
extern "system" fn graphics_constants(
    this: This,
    slot: u32,
    count: u32,
    values: *const u32,
    offset: u32,
) {
    constants(this, GRAPHICS_CONSTANTS, slot, count, values, offset);
}
fn bind_table(this: This, compute: bool, slot: u32, handle: u64) {
    let noted = crate::tablefill::noted(handle);
    front(this).put(
        TABLE,
        &[
            u64::from(compute) | u64::from(noted.is_some()) << 1 | u64::from(slot) << 32,
            handle,
            noted.unwrap_or(0),
        ],
    );
}
extern "system" fn compute_table(this: This, slot: u32, handle: u64) {
    bind_table(this, true, slot, handle);
}
extern "system" fn graphics_table(this: This, slot: u32, handle: u64) {
    bind_table(this, false, slot, handle);
}
fn root_view(this: This, compute: bool, uav: bool, slot: u32, address: u64) {
    let size = state::root_size(compute, uav, slot, address);
    front(this).put(
        ROOT_VIEW,
        &[u64::from(compute) | u64::from(slot) << 32, address, size],
    );
}
extern "system" fn compute_srv(this: This, slot: u32, address: u64) {
    root_view(this, true, false, slot, address);
}
extern "system" fn graphics_srv(this: This, slot: u32, address: u64) {
    root_view(this, false, false, slot, address);
}
extern "system" fn compute_uav(this: This, slot: u32, address: u64) {
    root_view(this, true, true, slot, address);
}
extern "system" fn graphics_uav(this: This, slot: u32, address: u64) {
    root_view(this, false, true, slot, address);
}
extern "system" fn index_buffer(this: This, view: *const IndexView) {
    front(this).put_with(
        INDEX_BUFFER,
        &[u64::from(!view.is_null())],
        &[bytes_of(view, usize::from(!view.is_null()))],
    );
}
extern "system" fn vertex_buffers(this: This, start: u32, count: u32, views: *const VertexView) {
    front(this).put_with(
        VERTEX_BUFFERS,
        &[
            u64::from(start) | u64::from(count) << 32,
            u64::from(!views.is_null()),
        ],
        &[bytes_of(
            views,
            if views.is_null() { 0 } else { count as usize },
        )],
    );
}
extern "system" fn targets(
    this: This,
    count: u32,
    handles: *const u64,
    one_range: i32,
    depth: *const u64,
) {
    let count = if handles.is_null() {
        0
    } else {
        (count as usize).min(8)
    };
    // SAFETY: optional readable depth handle.
    let depth = unsafe { depth.as_ref() }.copied().unwrap_or(0);
    let f = front(this);
    let mut records = [0u64; RECORD * 9];
    let mut present = 0;
    for i in 0..count {
        // SAFETY: caller supplies count handles or the first handle in a range.
        let handle = unsafe {
            if one_range != 0 {
                *handles + 128 * i as u64
            } else {
                *handles.add(i)
            }
        };
        present |= u64::from(handle != 0) << i;
        records[i * RECORD..(i + 1) * RECORD].copy_from_slice(&record(f, handle));
    }
    records[count * RECORD..(count + 1) * RECORD].copy_from_slice(&record(f, depth));
    f.put_with(
        TARGETS,
        &[count as u64, present, u64::from(depth != 0)],
        &[bytes_of(records.as_ptr(), (count + 1) * RECORD)],
    );
}
extern "system" fn clear_rtv(
    this: This,
    handle: u64,
    color: *const [f32; 4],
    count: u32,
    rects: *const Rect,
) {
    if handle == 0 || color.is_null() {
        return;
    }
    let count = if rects.is_null() { 0 } else { count };
    let f = front(this);
    let view = record(f, handle);
    f.put_with(
        CLEAR_RTV,
        &[u64::from(count)],
        &[
            bytes_of(view.as_ptr(), RECORD),
            bytes_of(color, 1),
            bytes_of(rects, count as usize),
        ],
    );
}
extern "system" fn clear_dsv(
    this: This,
    handle: u64,
    flags: u32,
    depth: f32,
    stencil: u8,
    count: u32,
    rects: *const Rect,
) {
    if handle == 0 {
        return;
    }
    let count = if rects.is_null() { 0 } else { count };
    let f = front(this);
    let view = record(f, handle);
    f.put_with(
        CLEAR_DSV,
        &[
            u64::from(count),
            u64::from(flags) | u64::from(stencil) << 32,
            Word::word(depth),
        ],
        &[
            bytes_of(view.as_ptr(), RECORD),
            bytes_of(rects, count as usize),
        ],
    );
}
extern "system" fn copy_texture_region(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
) {
    if dst.is_null() || src.is_null() {
        return;
    }
    let f = front(this);
    // SAFETY: caller supplies two readable copy locations.
    unsafe {
        f.retain((*dst).resource);
        f.retain((*src).resource);
    }
    f.put_with(
        COPY_TEXTURE,
        &[
            u64::from(x) | u64::from(y) << 32,
            u64::from(z) | u64::from(!source_box.is_null()) << 32,
        ],
        &[
            bytes_of(dst, 1),
            bytes_of(src, 1),
            bytes_of(source_box, usize::from(!source_box.is_null())),
        ],
    );
}
extern "system" fn copy_texture_region_x(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
    _flags: u32,
) {
    copy_texture_region(this, dst, x, y, z, src, source_box);
}

// PIX is uncommon: synchronously drain preceding commands and forward to the
// native recording. This preserves nested marker state across list cuts.
extern "system" fn set_marker(this: This, metadata: u32, data: *const std::ffi::c_void, size: u32) {
    super::set_marker(for_external(this), metadata, data, size);
}
extern "system" fn begin_event(
    this: This,
    metadata: u32,
    data: *const std::ffi::c_void,
    size: u32,
) {
    super::begin_event(for_external(this), metadata, data, size);
}
extern "system" fn end_event(this: This) {
    super::end_event(for_external(this));
}
extern "system" fn insert_gpu_marker(
    this: This,
    opcode: u8,
    data: *const std::ffi::c_void,
    size: u32,
) {
    super::insert_gpu_marker(for_external(this), opcode, data, size);
}

fn translate(list: This, chunk: &mut Chunk, abandoned: &AtomicBool) -> bool {
    let stream = &chunk.words;
    let (mut i, mut closed) = (0, false);
    while i < stream.len() {
        let (op, len) = (stream[i] & 0xffff, (stream[i] >> 16) as usize);
        let w = &stream[i + 1..i + 1 + len];
        i += 1 + len;
        let skip = abandoned.load(Acquire);
        if op == UPLOAD {
            if let Some(Upload(block, place, size)) = chunk.uploads[w[0] as usize].take() {
                // SAFETY: exclusive back list of this recording.
                let back = unsafe { &*list.cast::<List>() };
                held(&back.uploads).push(block);
                if back.host.is_some() && !skip {
                    held(&back.state).upload_block(place, size);
                }
            }
            continue;
        }
        if skip && op != CLOSE && op != RESET {
            continue;
        }
        if run_plain(op, list, w) {
            continue;
        }
        let n = w.first().map_or(0, |&n| n as usize);
        match op {
            RESET => {
                let allocator = std::ptr::NonNull::<u64>::dangling()
                    .as_ptr()
                    .cast_const()
                    .cast();
                super::reset(list, allocator, w[0] as This);
            }
            CLOSE => {
                super::close(list);
                closed = true;
            }
            BARRIER => {
                super::barrier(list, n as u32, at_or(w, 1));
            }
            BARRIER_GROUPS => {
                if w[1] == 0 {
                    super::barrier_groups(list, n as u32, std::ptr::null());
                    continue;
                }
                let mut groups = [Group {
                    kind: 0,
                    count: 0,
                    records: std::ptr::null(),
                }; 256];
                let mut from = 2 + n;
                for (i, &head) in w[2..2 + n].iter().enumerate() {
                    let (kind, count) = (head as u32, (head >> 32) as u32);
                    let bytes = group_record_size(kind).unwrap() * count as usize;
                    groups[i] = Group {
                        kind,
                        count,
                        records: at(w, from, bytes),
                    };
                    from += bytes.div_ceil(8);
                }
                super::barrier_groups(list, n as u32, groups.as_ptr().cast());
            }
            VIEWPORTS => state::viewports(list, n as u32, at(w, 1, n)),
            SCISSORS => state::scissors(list, n as u32, at(w, 1, n)),
            BLEND_FACTOR => state::blend_factor(list, at(w, 1, n)),
            HEAPS => state::heaps(list, n as u32, at(w, 1, n)),
            COMPUTE_CONSTANTS => state::compute_constants(
                list,
                w[0] as u32,
                w[1] as u32,
                at(w, 2, w[1] as usize),
                (w[0] >> 32) as u32,
            ),
            GRAPHICS_CONSTANTS => state::graphics_constants(
                list,
                w[0] as u32,
                w[1] as u32,
                at(w, 2, w[1] as usize),
                (w[0] >> 32) as u32,
            ),
            TABLE => with_state(list, |_, s| {
                s.set_table_noted(
                    w[0] & 1 != 0,
                    (w[0] >> 32) as u32,
                    w[1],
                    (w[0] & 2 != 0).then_some(w[2]),
                )
            }),
            ROOT_VIEW => with_state(list, |_, s| {
                s.set_view(w[0] & 1 != 0, (w[0] >> 32) as u32, w[1], w[2])
            }),
            INDEX_BUFFER => state::index_buffer(list, at(w, 1, n)),
            VERTEX_BUFFERS => state::vertex_buffers(
                list,
                w[0] as u32,
                (w[0] >> 32) as u32,
                if w[1] == 0 {
                    std::ptr::null()
                } else {
                    at_or(w, 2)
                },
            ),
            TARGETS => {
                let mut handles = [0u64; 8];
                let place = |k: usize| w[3 + k * RECORD..].as_ptr() as u64;
                for (k, h) in handles.iter_mut().enumerate().take(n) {
                    if w[1] >> k & 1 != 0 {
                        *h = place(k);
                    }
                }
                let depth = if w[2] == 0 { 0 } else { place(n) };
                state::targets(list, n as u32, handles.as_ptr(), 0, &depth);
            }
            CLEAR_RTV => super::clear_rtv(
                list,
                w[1..].as_ptr() as u64,
                at_or(w, 1 + RECORD),
                n as u32,
                at(w, 1 + RECORD + 2, n),
            ),
            CLEAR_DSV => super::clear_dsv(
                list,
                w[3..].as_ptr() as u64,
                w[1] as u32,
                Word::unword(w[2]),
                (w[1] >> 32) as u8,
                n as u32,
                at(w, 3 + RECORD, n),
            ),
            COPY_TEXTURE => {
                let step = size_of::<CopyLocation>().div_ceil(8);
                super::copy_texture_region(
                    list,
                    at_or(w, 2),
                    w[0] as u32,
                    (w[0] >> 32) as u32,
                    w[1] as u32,
                    at_or(w, 2 + step),
                    at(w, 2 + 2 * step, (w[1] >> 32) as usize),
                );
            }
            _ => unreachable!("private deferred opcode"),
        }
    }
    closed
}

pub(super) const fn table(newer: bool) -> [*const (); 160] {
    let mut table = super::list_table(newer);
    let mut i = 0;
    while i < MINE.len() {
        let (slot, method) = MINE[i];
        table[if newer { newer_slot(slot) } else { slot }] = method;
        i += 1;
    }
    if newer {
        table[59] = insert_gpu_marker as *const ();
        table[142] = quad_mask as *const ();
        table[146] = barrier_groups as *const ();
        table[148] = allocate_upload as *const ();
    }
    table
}
const MINE: &[(usize, *const ())] = &[
    (9, list_close as *const ()),
    (10, list_reset as *const ()),
    (12, draw as *const ()),
    (13, draw_indexed as *const ()),
    (14, dispatch as *const ()),
    (15, copy_buffer_region as *const ()),
    (16, copy_texture_region as *const ()),
    (17, copy_resource as *const ()),
    (19, resolve as *const ()),
    (20, topology as *const ()),
    (21, viewports as *const ()),
    (22, scissors as *const ()),
    (23, blend_factor as *const ()),
    (24, stencil_ref as *const ()),
    (25, set_pipeline as *const ()),
    (26, barrier as *const ()),
    (28, begin_query as *const ()),
    (29, end_query as *const ()),
    (30, resolve_queries as *const ()),
    (32, heaps as *const ()),
    (35, compute_table as *const ()),
    (36, graphics_table as *const ()),
    (37, compute_constant as *const ()),
    (38, graphics_constant as *const ()),
    (39, compute_constants as *const ()),
    (40, graphics_constants as *const ()),
    (41, compute_view as *const ()),
    (42, graphics_view as *const ()),
    (43, compute_srv as *const ()),
    (44, graphics_srv as *const ()),
    (45, compute_uav as *const ()),
    (46, graphics_uav as *const ()),
    (47, index_buffer as *const ()),
    (48, vertex_buffers as *const ()),
    (50, targets as *const ()),
    (51, clear_dsv as *const ()),
    (52, clear_rtv as *const ()),
    (56, set_marker as *const ()),
    (57, begin_event as *const ()),
    (58, end_event as *const ()),
    (59, execute_indirect as *const ()),
    (60, copy_memory as *const ()),
    (68, depth_bounds as *const ()),
    (69, write32 as *const ()),
    (70, write64 as *const ()),
    (71, wait_value as *const ()),
    (72, wait_value64 as *const ()),
    (78, dispatch_x as *const ()),
    (83, copy_texture_region_x as *const ()),
    (84, copy_resource_x as *const ()),
    (98, dispatch_mesh_x as *const ()),
    (127, dispatch_mesh as *const ()),
    (129, sync_cache as *const ()),
    (130, sync_wait as *const ()),
    (137, list_reset_x as *const ()),
];

#[cfg(test)]
mod tests;
