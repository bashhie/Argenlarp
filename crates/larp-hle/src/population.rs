//! Reduction-only ambient population controls. The title still owns every
//! spawn, simulation budget, entity handle and retirement decision.
//!
//! Getter locations were identified by ZerefDragnee1l in larpcity/larp#2563
//! (GPL-3.0-or-later) and checked against the recognized local executable.
//! Deliberately excludes its desired-ped-cap and scenario-ped hooks: those
//! affect shared population budgets and scenario actors, not just ambient peds.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const ONE: u32 = 1.0f32.to_bits();
static CROWD: AtomicU32 = AtomicU32::new(ONE);
static TRAFFIC: AtomicU32 = AtomicU32::new(ONE);
static READY: AtomicU32 = AtomicU32::new(0);
static ORIGINAL: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];

// All three functions are no-argument scalar getters. Ordinary Win64 wrappers
// provide unwind metadata and shadow space, unlike the upstream naked wrapper.
extern "system" fn pedestrians() -> f32 {
    // SAFETY: published before the detour; exact no-argument getter ABI.
    let original: extern "system" fn() -> f32 =
        unsafe { std::mem::transmute(ORIGINAL[0].load(Ordering::Acquire)) };
    original() * f32::from_bits(CROWD.load(Ordering::Relaxed))
}
extern "system" fn road() -> f32 {
    // SAFETY: as pedestrians.
    let original: extern "system" fn() -> f32 =
        unsafe { std::mem::transmute(ORIGINAL[1].load(Ordering::Acquire)) };
    original() * f32::from_bits(TRAFFIC.load(Ordering::Relaxed))
}
extern "system" fn parked() -> f32 {
    // SAFETY: as pedestrians.
    let original: extern "system" fn() -> f32 =
        unsafe { std::mem::transmute(ORIGINAL[2].load(Ordering::Acquire)) };
    original() * f32::from_bits(TRAFFIC.load(Ordering::Relaxed))
}

const SITES: [(usize, &[u8]); 3] = [
    (0x4ed4f00, &[0xc5, 0xfa, 0x10, 0x05, 0x78, 0x09, 0xf0, 0x01]),
    (0x513f300, &[0xc5, 0xfa, 0x10, 0x05, 0x0c, 0x8a, 0x36, 0x05]),
    (0x4f566a0, &[0xc5, 0xfa, 0x10, 0x05, 0x78, 0x16, 0x55, 0x05]),
];

/// Before title execution only. Entire groups are checked before installing;
/// a failed traffic group is rolled back, never left partly active.
///
/// # Safety
/// `base` is the recognized mapped executable and no title thread runs yet.
pub unsafe fn install(hash: &str, base: usize) -> Result<(), String> {
    if !hash.eq_ignore_ascii_case(BUILD) {
        return Ok(());
    }
    let hooks = [
        pedestrians as *const () as usize,
        road as *const () as usize,
        parked as *const () as usize,
    ];
    for (group, indices) in [(1, &[0usize][..]), (2, &[1usize, 2][..])] {
        // SAFETY: recognized mapped image, before execution.
        if indices.iter().any(|&i| unsafe { std::slice::from_raw_parts((base + SITES[i].0) as *const u8, SITES[i].1.len()) } != SITES[i].1) {
            tracing::warn!(group, "population hooks: signature mismatch; group disabled");
            continue;
        }
        let mut placed = Vec::new();
        let mut complete = true;
        for &i in indices {
            let (rva, bytes) = SITES[i];
            // SAFETY: exact getter signature and checked whole first instruction.
            match unsafe { larp_loader::detour(base + rva, bytes, &[4], hooks[i], &ORIGINAL[i]) } {
                Ok(()) => placed.push(i),
                Err(error) => {
                    tracing::warn!(group, %error, "population hooks: installation failed; rolling back group");
                    complete = false;
                    break;
                }
            }
        }
        if !complete {
            for &i in placed.iter().rev() {
                let (rva, bytes) = SITES[i];
                // SAFETY: only our exact detour bytes, no title thread started.
                let current =
                    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) }
                        .to_vec();
                unsafe { larp_loader::patch(base + rva, &current, bytes) }.map_err(|error| {
                    format!("Population hook rollback failed; title was not started: {error}")
                })?;
                ORIGINAL[i].store(0, Ordering::Release);
            }
        } else {
            READY.fetch_or(group, Ordering::Release);
            tracing::info!(
                group,
                "population hooks: ambient density getters installed; scenario actors and population caps unchanged"
            );
        }
    }
    Ok(())
}

pub fn available(traffic: bool) -> bool {
    READY.load(Ordering::Acquire) & if traffic { 2 } else { 1 } != 0
}

fn scale(value: Option<f64>) -> u32 {
    value
        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
        .map_or(ONE, |v| (v as f32).to_bits())
}

/// One atomic store; each simulation-thread getter observes a whole value.
/// No entity is touched from the input thread and no entity is forcibly removed.
pub fn request(traffic: bool, value: Option<f64>) {
    let cell = if traffic { &TRAFFIC } else { &CROWD };
    cell.store(scale(value), Ordering::Release);
}

pub fn status(traffic: bool) -> String {
    if !available(traffic) {
        return "Unavailable: recognized ambient population getter hooks are absent.".into();
    }
    let bits = if traffic { &TRAFFIC } else { &CROWD }.load(Ordering::Acquire);
    format!(
        "Ambient density request {:.0}%; title spawn/retirement lifecycle owns the resulting population. Existing actors are retained.",
        f32::from_bits(bits) * 100.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn getter_wrappers_apply_independent_atomic_requests_to_the_original_result() {
        let _globals = crate::settings::test_globals();
        extern "system" fn pedestrian() -> f32 {
            0.8
        }
        extern "system" fn road_vehicle() -> f32 {
            0.6
        }
        extern "system" fn parked_vehicle() -> f32 {
            0.4
        }
        let old = ORIGINAL.each_ref().map(|o| o.load(Ordering::Acquire));
        for (slot, address) in ORIGINAL.iter().zip([
            pedestrian as *const () as usize,
            road_vehicle as *const () as usize,
            parked_vehicle as *const () as usize,
        ]) {
            slot.store(address, Ordering::Release);
        }
        request(false, Some(0.5));
        request(true, Some(0.25));
        assert!((pedestrians() - 0.4).abs() < 1e-6);
        assert!((road() - 0.15).abs() < 1e-6);
        assert!((parked() - 0.1).abs() < 1e-6);
        request(false, None);
        request(true, None);
        assert_eq!(pedestrians(), 0.8);
        assert_eq!(road(), 0.6);
        assert_eq!(parked(), 0.4);
        for (slot, address) in ORIGINAL.iter().zip(old) {
            slot.store(address, Ordering::Release);
        }
    }

    #[test]
    fn population_values_are_reduction_only_and_invalid_requests_restore_the_title_baseline() {
        for invalid in [f64::NAN, f64::INFINITY, -0.1, 1.01] {
            assert_eq!(scale(Some(invalid)), ONE);
        }
        assert_eq!(scale(None), ONE);
        assert_eq!(f32::from_bits(scale(Some(0.5))), 0.5);
        assert_eq!(f32::from_bits(scale(Some(0.0))), 0.0);
        assert_eq!(SITES.len(), 3, "no desired-cap or scenario-ped hook");
    }
}
