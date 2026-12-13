//! Informational UI policy, independent of renderer and pipeline scheduling.
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

static NOTIFICATIONS: AtomicBool = AtomicBool::new(true);
// 0 inherits master, 1 explicitly hides, 2 explicitly shows.
static PIPELINES: AtomicU8 = AtomicU8::new(0);
static GENERATION: AtomicU8 = AtomicU8::new(0);

pub fn notifications() -> bool { NOTIFICATIONS.load(Relaxed) }
pub fn set_notifications(on: bool) { NOTIFICATIONS.store(on, Relaxed); }
pub fn set_pipeline(mode: u8) { PIPELINES.store(mode.min(2), Relaxed); }
pub fn set_generation(mode: u8) { GENERATION.store(mode.min(2), Relaxed); }
pub fn resolve(master: bool, mode: u8) -> bool { match mode { 1 => false, 2 => true, _ => master } }
pub fn pipelines() -> bool { resolve(notifications(), PIPELINES.load(Relaxed)) }
pub fn generation() -> bool { resolve(notifications(), GENERATION.load(Relaxed)) }

#[cfg(test)]
mod tests {
    #[test]
    fn explicit_controls_override_master_independently() {
        for master in [false, true] {
            assert_eq!(super::resolve(master, 0), master);
            assert!(!super::resolve(master, 1));
            assert!(super::resolve(master, 2));
        }
    }
}
