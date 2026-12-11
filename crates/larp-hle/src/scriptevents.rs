//! Shared, checked native UI event dispatch.
//! Adapted from larpcity/larp PR #2530 (GPL-3.0-or-later), head ff01eebe.
//! Unhandled events always reach the original title function.

use larp_loader::LoadedImage;
use std::sync::{Mutex, OnceLock};

const EVENT_SLOT: u32 = 0x062f_1010;
const ENTER_RVA: u32 = 0x027d_d320;
const ENTER_PROLOGUE: [u8; 11] = [
    0x56, 0x57, 0x48, 0x83, 0xec, 0x38, 0x48, 0x8d, 0x7c, 0x24, 0x20,
];
const HASH_AT: usize = 0x20;
type Enter = unsafe extern "system" fn(*mut u8);
pub type Receiver = fn(u32) -> bool;

static ORIGINAL: OnceLock<usize> = OnceLock::new();
static INSTALLING: Mutex<()> = Mutex::new(());
static RECEIVERS: Mutex<[Option<Receiver>; 8]> = Mutex::new([None; 8]);

pub fn register(receiver: Receiver) -> Result<(), &'static str> {
    let mut receivers = RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
    if receivers
        .iter()
        .flatten()
        .any(|&r| std::ptr::fn_addr_eq(r, receiver))
    {
        return Ok(());
    }
    let slot = receivers
        .iter_mut()
        .find(|r| r.is_none())
        .ok_or("native UI event receiver limit reached")?;
    *slot = Some(receiver);
    Ok(())
}

fn handled(hash: u32, receivers: &[Option<Receiver>]) -> bool {
    receivers.iter().flatten().any(|receiver| receiver(hash))
}

/// # Safety
/// `image` is the identified, relocated Series 1.0.2.1 build. Installation
/// must finish before any title thread starts.
pub unsafe fn install(image: &LoadedImage) -> Result<(), &'static str> {
    let _guard = INSTALLING.lock().unwrap_or_else(|e| e.into_inner());
    if ORIGINAL.get().is_some() {
        return Err("native event dispatcher already installed");
    }
    let entry = image
        .code_address(ENTER_RVA)
        .map_err(|_| "invalid native event entry")?;
    // SAFETY: image-checked slot and executable address; no title thread runs.
    if unsafe { image.read_pointer(EVENT_SLOT) }.ok() != Some(entry)
        || unsafe { std::slice::from_raw_parts(entry as *const u8, ENTER_PROLOGUE.len()) }
            != ENTER_PROLOGUE
    {
        return Err("native event slot or signature mismatch");
    }
    // SAFETY: validated vtable slot, only replaced before title startup.
    unsafe { image.write_pointer(EVENT_SLOT, entered as *const () as usize) }
        .map_err(|_| "native event slot write failed")?;
    let _ = ORIGINAL.set(entry);
    Ok(())
}

unsafe extern "system" fn entered(state: *mut u8) {
    // SAFETY: this vtable entry receives a live title script-event state.
    let hash = unsafe { state.add(HASH_AT).cast::<u32>().read_unaligned() };
    let receivers = *RECEIVERS.lock().unwrap_or_else(|e| e.into_inner());
    if handled(hash, &receivers) {
        return;
    }
    if let Some(&original) = ORIGINAL.get() {
        // SAFETY: original validated function, with the original argument/ABI.
        unsafe { std::mem::transmute::<usize, Enter>(original)(state) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_events_forward_and_registered_handlers_share_one_dispatch() {
        fn first(hash: u32) -> bool {
            hash == 7
        }
        fn second(hash: u32) -> bool {
            hash == 9
        }
        let receivers: [Option<Receiver>; 3] = [Some(first), Some(second), None];
        assert!(handled(7, &receivers));
        assert!(handled(9, &receivers));
        assert!(!handled(8, &receivers));
        assert!(!handled(7, &[]));
    }
}
