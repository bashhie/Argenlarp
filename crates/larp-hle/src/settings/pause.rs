//! Native pause-menu entry for the unified ARGENLARP shell.
//! Adapted from larpcity/larp PR #2530 (GPL-3.0-or-later), head ff01eebe.
//! Only the recognized build and two complete hash-checked resources are edited,
//! in process memory. No archive, executable or original configuration is saved.

mod resources;

use larp_loader::{
    LoadedImage,
    callhook::{self, Regs},
    detour,
};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

const OPEN_CENTER: u32 = 0xb7feaa4a;
const LABEL_KEY: u32 = 0x53860577;
const MAX_STREAMS: usize = 16;
type DestroyReader = unsafe extern "system" fn(*mut u8);
type LookupText = unsafe extern "system" fn(*mut u8, u32, u32) -> *const std::ffi::c_char;
type ReadStream = unsafe extern "system" fn(*mut u64, *mut u8, u32) -> u32;
static ORIGINAL_DESTROY: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_LOOKUP: AtomicUsize = AtomicUsize::new(0);
static READ_STREAM: OnceLock<ReadStream> = OnceLock::new();
static STREAMS: Mutex<Vec<(Box<[u64; 6]>, Vec<u8>)>> = Mutex::new(Vec::new());
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// # Safety
/// The runner must identify the mapped, relocated Series 1.0.2.1 build and
/// install the shared script-event dispatcher before this, before title threads.
pub unsafe fn install(image: &LoadedImage) -> Result<(), &'static str> {
    let read = image
        .code_address(0x051d_2260)
        .map_err(|_| "invalid RBF reader")?;
    // SAFETY: identified build's stream read function, checked executable RVA.
    READ_STREAM
        .set(unsafe { std::mem::transmute::<usize, ReadStream>(read) })
        .map_err(|_| "pause reader already configured")?;
    let destructor = image
        .code_address(0x0164_2120)
        .map_err(|_| "invalid RBF destructor")?;
    // SAFETY: verified whole-instruction signature and identified build, stopped title.
    unsafe {
        detour(
            destructor,
            &[0x56, 0x57, 0x48, 0x83, 0xec, 0x28],
            &[],
            destroy_rbf_reader as *const () as usize,
            &ORIGINAL_DESTROY,
        )
    }
    .map_err(|_| "RBF destructor signature mismatch")?;
    let text = image
        .code_address(0x0375_d280)
        .map_err(|_| "invalid UI text resolver")?;
    // SAFETY: verified instructions/ABI, no title thread runs.
    unsafe {
        detour(
            text,
            &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40],
            &[],
            lookup_text as *const () as usize,
            &ORIGINAL_LOOKUP,
        )
    }
    .map_err(|_| "pause label signature mismatch")?;
    for rva in [0x0406_5888, 0x016b_31e8] {
        let site = image
            .code_address(rva)
            .map_err(|_| "invalid RBF constructor call")?;
        let constructor = image
            .code_address(0x016b_3200)
            .map_err(|_| "invalid RBF constructor")?;
        // SAFETY: redirect_call verifies that the call targets the expected constructor.
        unsafe { callhook::redirect_call(site, constructor, observe_rbf_stream) }
            .map_err(|_| "RBF constructor call mismatch")?;
    }
    crate::scriptevents::register(takes_event)?;
    ACTIVE.store(true, Ordering::Release);
    tracing::info!("ARGENLARP native pause hooks installed; resources remain content checked");
    Ok(())
}

unsafe extern "C" fn observe_rbf_stream(regs: *mut Regs) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: verified constructor calls pass a live stream as argument two.
    let stream = unsafe { (*regs).rdx as *const [u64; 6] };
    if stream.is_null() {
        return;
    }
    // SAFETY: the identified stream prefix contains the buffer/cursor/capacity.
    let fields = unsafe { stream.read_unaligned() };
    let buffer = fields[2] as *const u8;
    let position = fields[4] as u32;
    let size = (fields[4] >> 32) as usize;
    let capacity = fields[5] as u32 as usize;
    if buffer.is_null()
        || fields[3] != 0
        || position != 4
        || size < resources::PREFIX_LEN
        || !(size..=65_536).contains(&capacity)
    {
        return;
    }
    // SAFETY: title stream reports `size` initialized bytes within its buffer.
    let first = unsafe { std::slice::from_raw_parts(buffer, size) };
    if !first.starts_with(b"RBF0") {
        return;
    }
    let prefix = blake3::hash(&first[..resources::PREFIX_LEN]);
    let Some(resource) = resources::RESOURCES.iter().find(|r| r.matches(prefix)) else {
        return;
    };
    let patched = if let Some(patched) = resource.patched.get() {
        patched
    } else {
        let Some(read) = READ_STREAM.get() else {
            return;
        };
        let mut staging = vec![0u8; capacity];
        staging[..size].copy_from_slice(first);
        let mut reader = fields;
        reader[2] = staging.as_mut_ptr() as u64;
        let mut original = vec![0u8; resource.size];
        // SAFETY: a copied stream with its own refill buffer and explicit file
        // offset; the title's original cursor/buffer remains untouched.
        let count = unsafe {
            read(
                reader.as_mut_ptr(),
                original.as_mut_ptr().add(position as usize),
                (original.len() - position as usize) as u32,
            )
        };
        if count as usize != original.len() - position as usize {
            tracing::warn!("ARGENLARP pause menu: incomplete resource read");
            return;
        }
        original[..position as usize].copy_from_slice(b"RBF0");
        let Some(patched) = resource.patch(&original) else {
            tracing::warn!("ARGENLARP pause menu: content check refused resource");
            return;
        };
        tracing::info!(
            bytes = patched.len(),
            "ARGENLARP pause menu: resource edited in memory"
        );
        resource.patched.get_or_init(|| patched)
    };
    let mut streams = STREAMS.lock().unwrap_or_else(|e| e.into_inner());
    if streams.len() >= MAX_STREAMS {
        tracing::warn!("ARGENLARP pause menu: shadow reader limit reached");
        return;
    }
    let mut buffer = patched.to_vec();
    let mut shadow = Box::new(fields);
    shadow[2] = buffer.as_mut_ptr() as u64;
    shadow[4] = ((buffer.len() as u64) << 32) | u64::from(position);
    shadow[5] = buffer.len() as u64;
    // SAFETY: owned stream/buffer stay live until the reader's destructor returns.
    unsafe { (*regs).rdx = shadow.as_ptr() as u64 };
    streams.push((shadow, buffer));
}

unsafe extern "system" fn destroy_rbf_reader(reader: *mut u8) {
    let stream = if reader.is_null() {
        0
    } else {
        // SAFETY: the title destructor's live reader keeps its stream pointer at +8.
        unsafe { reader.cast::<u64>().add(1).read_unaligned() }
    };
    let original = ORIGINAL_DESTROY.load(Ordering::Acquire);
    // SAFETY: the detour publishes a valid trampoline before installation.
    unsafe { std::mem::transmute::<usize, DestroyReader>(original)(reader) };
    release_shadow_stream(stream);
}

fn release_shadow_stream(stream: u64) {
    let mut streams = STREAMS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(index) = streams
        .iter()
        .position(|(shadow, _)| shadow.as_ptr() as u64 == stream)
    {
        streams.swap_remove(index);
    }
}

unsafe extern "system" fn lookup_text(
    cache: *mut u8,
    key: u32,
    policy: u32,
) -> *const std::ffi::c_char {
    if key == LABEL_KEY && ACTIVE.load(Ordering::Acquire) {
        return c"ARGENLARP".as_ptr();
    }
    // SAFETY: original title text-lookup trampoline, with unchanged args/ABI.
    unsafe {
        std::mem::transmute::<usize, LookupText>(ORIGINAL_LOOKUP.load(Ordering::Acquire))(
            cache, key, policy,
        )
    }
}

fn takes_event(event: u32) -> bool {
    if ACTIVE.load(Ordering::Acquire) && event == OPEN_CENTER {
        super::menu::request_open();
        tracing::info!("ARGENLARP pause menu: opening unified runtime center");
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_owned_shadow_is_released_and_the_label_is_stable() {
        let shadow = Box::new([0u64; 6]);
        let at = shadow.as_ptr() as u64;
        STREAMS.lock().unwrap().push((shadow, vec![0; 8]));
        release_shadow_stream(0);
        assert!(
            STREAMS
                .lock()
                .unwrap()
                .iter()
                .any(|(s, _)| s.as_ptr() as u64 == at)
        );
        release_shadow_stream(at);
        assert!(
            !STREAMS
                .lock()
                .unwrap()
                .iter()
                .any(|(s, _)| s.as_ptr() as u64 == at)
        );
    }
}
