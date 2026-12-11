//! The card's memory as one budget for the whole layer: what the system
//! allows, what the layer aims to stay under, and what each pool may be
//! asked to give up for it.
//!
//! The system accounts a budget of the card's own memory to the process and
//! does not refuse what goes past it: it moves the excess to the PC's
//! memory, the card then reads it from there, and frames take seconds until
//! the device is removed (two release runs on a card with a budget of
//! 7.1 GB, as a Series S: 11.8 and 13.6 GB in use at the removal). Nothing
//! of the title's sizes itself by the host's card (its budgets are constants
//! by console), so the bound is the layer's to keep. `crate::hostmem` is
//! the account of what each pool holds; this module is what is done with it.
//!
//! **The figures.** The system's budget and use ([`figures`]) are asked once
//! every 50 ms and held: readers share one snapshot, and
//! a copy made on a title thread costs no call into the system. The launch
//! may name a lower budget (`larp run --card-budget`, [`ask`]): for a
//! card other programs share, and for a run on a large card that is to
//! behave as a small one.
//!
//! **The target** is the budget less a margin ([`Figures::target`]): the
//! system's budget moves by hundreds of MB while a title runs, and what no
//! pool names (the runtime's and the driver's own) grows with it. The layer
//! aims to keep the use at or under the target.
//!
//! **The classes.** A pool is of one class ([`Class`]), which says what is
//! done with it when the use nears the target, in this order:
//! - a cache is dropped (the kept mip textures, `crate::mips` `Store::trim`;
//!   free space of the layer's heaps);
//! - what can be placed in the PC's memory instead is placed there
//!   ([`placement`], asked when a copy is made);
//! - the title's own demand is left to the title, which bounds it by its
//!   stream budget: that budget stepped down while the world ran had the
//!   title retry refused loads tens of thousands of times a frame and shed
//!   slowly, so nothing here moves it; the player can ask for coarser
//!   streamed textures (the texture detail, [`ask_texture_drop`]), which the
//!   title then streams by its own level choice;
//! - the rest is required and is never refused.
//!
//! What was given up is counted in every build and said with the account's
//! line ([`line`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::hostmem::Pool;

/// What may be done with a pool's memory when the use nears the target
/// (module comment), in the order it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Class {
    /// Held to save work, made again from what the title or the layer still
    /// has: dropped first.
    Cache = 0,
    /// On the card for speed, with a variant in the PC's memory.
    Placeable,
    /// What the title streams, bounded by its own stream budget.
    TitleDemand,
    /// What the title's frame cannot do without.
    Required,
}

/// Every class, in [`Class`]'s order, with its name in the line.
pub(crate) const CLASSES: [(Class, &str); 4] = [
    (Class::Cache, "cache"),
    (Class::Placeable, "placeable"),
    (Class::TitleDemand, "the title's streaming"),
    (Class::Required, "required"),
];

/// The class of `pool`'s memory on the card. The streamed textures are two
/// classes in one pool: the kept ones are a cache, counted apart by the
/// caller (`crate::mips::kept_bytes`).
pub(crate) fn class(pool: Pool) -> Class {
    match pool {
        Pool::Streamed | Pool::Geometry => Class::TitleDemand,
        Pool::Copies | Pool::Bind => Class::Placeable,
        Pool::Textures
        | Pool::FedHeap
        | Pool::RayTracing
        | Pool::FrameGen
        | Pool::Sharpen
        | Pool::Upload
        | Pool::ReadBack
        | Pool::Diagnostics
        | Pool::AliasPool => Class::Required,
    }
}

/// The budget the launch asked for, in bytes; 0: the system's.
static ASKED: AtomicU64 = AtomicU64::new(0);

/// The launch names a budget of the card's memory (`larp run
/// --card-budget`), in bytes: it takes the place of the system's where it
/// is lower. Call before the title runs.
pub fn ask(budget: Option<u64>) {
    ASKED.store(budget.unwrap_or(0), Relaxed);
    if let Some(b) = budget {
        tracing::info!(
            "card memory: budget {} MB (--card-budget); the lower of it and the system's holds",
            b >> 20
        );
    }
}

/// The card's memory as the layer goes by it, in bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Figures {
    /// The budget: the system's, or the launch's where that is lower.
    pub(crate) budget: u64,
    /// The system's own budget.
    pub(crate) system: u64,
    /// The card's own memory in use, by the system's count.
    pub(crate) used: u64,
}

impl Figures {
    /// What the layer aims to stay under: the budget less a sixteenth of
    /// it, at least [`MARGIN_LEAST`].
    pub(crate) fn target(&self) -> u64 {
        self.budget
            .saturating_sub((self.budget / 16).max(MARGIN_LEAST))
    }

    /// The free space the streamed textures' heaps are held at while the
    /// use is near the target (`crate::mips` `Store::trim`): what the
    /// textures of the next frames take with no heap made. A sixteenth of
    /// the budget, between [`RESERVE_LEAST`] and [`RESERVE_MOST`].
    pub(crate) fn reserve(&self) -> u64 {
        (self.budget / 16).clamp(RESERVE_LEAST, RESERVE_MOST)
    }
}

/// The least margin between the budget and the target.
const MARGIN_LEAST: u64 = 256 << 20;
/// The bounds of [`Figures::reserve`].
const RESERVE_LEAST: u64 = 256 << 20;
const RESERVE_MOST: u64 = 1 << 30;

/// Query cadence shared across frames, including during loads.
const HELD: Duration = Duration::from_millis(50);

/// One system snapshot, with observed and reserved growth since it was taken.
struct Look {
    at: Option<Instant>,
    figures: Option<Figures>,
    /// Layer backing allocations before the DXGI query, across all local pools.
    backing: u64,
    /// Reservations whose allocation has not finished; survives a new snapshot.
    placed: u64,
    /// Successful placements since the snapshot, also covers untagged resources.
    committed: u64,
    growth: u64,
    shared: u64,
    pressure: Pressure,
}

static LOOK: Mutex<Look> = Mutex::new(Look {
    at: None,
    figures: None,
    backing: 0,
    placed: 0,
    committed: 0,
    growth: 0,
    shared: 0,
    pressure: Pressure::Normal,
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Pressure {
    Normal,
    Elevated,
    Critical,
}
static PRESSURE: AtomicU8 = AtomicU8::new(Pressure::Normal as u8);

/// Does not query DXGI or initialize the host; safe inside pool release paths.
pub(crate) fn pressure() -> Pressure {
    match PRESSURE.load(Relaxed) {
        1 => Pressure::Elevated,
        2 => Pressure::Critical,
        _ => Pressure::Normal,
    }
}

pub(crate) fn profile(sample: &mut crate::performance::Sample) {
    let values = LOOK
        .try_lock()
        .ok()
        .map(|look| {
            let f = look.effective();
            [
                f.map(|f| f.target()),
                f.map(|f| f.used),
                f.map(|_| look.placed),
                f.map(|_| look.growth),
                f.map(|_| look.pressure as u64),
                look.at
                    .map(|at| at.elapsed().as_millis().min(u128::from(u64::MAX)) as u64),
            ]
        })
        .unwrap_or([None; 6]);
    for (name, value) in [
        "memory_target_bytes",
        "memory_estimated_local_bytes",
        "memory_pending_placement_bytes",
        "memory_observed_growth_bytes",
        "memory_pressure_class",
        "memory_budget_age_ms",
    ]
    .into_iter()
    .zip(values)
    {
        sample.optional(name, value);
    }
}

fn pressure_after(was: Pressure, figures: Figures, shared_growing: bool) -> Pressure {
    let target = figures.target();
    let reserve = figures.reserve();
    if figures.used >= target
        || (shared_growing && figures.used.saturating_add(reserve / 2) >= target)
    {
        Pressure::Critical
    } else if figures.used.saturating_add(reserve) >= target
        || (was != Pressure::Normal
            && figures.used.saturating_add(reserve.saturating_mul(2)) >= target)
    {
        Pressure::Elevated
    } else {
        Pressure::Normal
    }
}

impl Look {
    fn effective(&self) -> Option<Figures> {
        self.figures.map(|mut f| {
            f.used = f
                .used
                .saturating_add(self.growth.max(self.committed))
                .saturating_add(self.placed);
            f
        })
    }

    #[cfg(test)]
    fn reserve(&mut self, bytes: u64) -> bool {
        self.reserve_with_generation(bytes, false)
    }

    fn reserve_with_generation(&mut self, bytes: u64, generation: bool) -> bool {
        let Some(f) = self.effective() else {
            let Some(next) = self.placed.checked_add(bytes) else {
                return false;
            };
            self.placed = next;
            return true;
        };
        let Some(next) = self.placed.checked_add(bytes) else {
            return false;
        };
        let Some(total) = f.used.checked_add(bytes) else {
            return false;
        };
        if total > placement_cap(f.budget, generation) {
            return false;
        }
        self.placed = next;
        true
    }
}

/// Backing allocations across streamed textures, RT, frame generation, heaps
/// and committed resources. Reading it does not initialize any allocator.
fn backing_bytes() -> u64 {
    crate::hostmem::local_backing_bytes()
        .saturating_add(crate::texheap::bytes().map_or(0, |b| b[0]))
}

fn locked_look() -> Option<std::sync::MutexGuard<'static, Look>> {
    // Before the look is kept: a later caller with a host gets its own.
    let host = crate::host::host_if_initialized()?;
    let mut l = LOOK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let backing = backing_bytes();
    l.growth = backing.saturating_sub(l.backing);
    if l.at.is_some_and(|at| at.elapsed() < HELD) {
        if let Some(f) = l.effective() {
            l.pressure = pressure_after(l.pressure, f, false);
            PRESSURE.store(l.pressure as u8, Relaxed);
        }
        return Some(l);
    }
    let asked = ASKED.load(Relaxed);
    let memory = host.video_memory();
    l.figures = memory.map(|[system, used, ..]| Figures {
        budget: if asked == 0 {
            system
        } else {
            system.min(asked)
        },
        system,
        used,
    });
    // Sample backing before DXGI: a concurrent allocation can be counted twice
    // briefly, but cannot disappear between the two independent observations.
    l.backing = backing;
    l.growth = 0;
    l.committed = 0;
    l.at = Some(Instant::now());
    let shared = memory.map_or(l.shared, |m| m[3]);
    let shared_growing = shared.saturating_sub(l.shared) >= 64 << 20;
    l.shared = shared;
    if let Some(f) = l.effective() {
        l.pressure = pressure_after(l.pressure, f, shared_growing);
        PRESSURE.store(l.pressure as u8, Relaxed);
    }
    add(LOOKS, 1);
    if l.figures.is_some_and(|f| f.used > f.target()) {
        add(LOOKS_OVER, 1);
    }
    Some(l)
}

/// The card's memory as the layer goes by it this frame; `None`: the
/// system reports no figures.
pub(crate) fn figures() -> Option<Figures> {
    locked_look()?.effective()
}

/// The texture detail the player asked for (`larp_game` `settings.rs`
/// `Target::TextureDetail`): how many levels below the title's choice every
/// streamed texture is asked for, 0 to 2. The title's own band choice is
/// replaced whole by one that takes this many bands off its answer
/// (`apps/larp` `hooks.rs` `stream_band`); the title then drops the
/// levels through its own jobs and sets its own views. Textures loaded
/// whole with their resource have no bands and keep every level.
static TEXTURE_DROP: AtomicU64 = AtomicU64::new(0);

/// Whether the title's band choice is the layer's (`stream_band` placed).
static TEXTURE_DROP_PLACED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The player's texture detail: `levels` below the title's choice.
pub fn ask_texture_drop(levels: u32) {
    let levels = levels.min(MOST_TEXTURE_DROP);
    if TEXTURE_DROP.swap(u64::from(levels), Relaxed) != u64::from(levels) {
        tracing::info!("card memory: streamed textures {levels} levels below the title's choice");
    }
}

/// The most levels [`ask_texture_drop`] takes: the bands are four, and the
/// coarsest stays.
const MOST_TEXTURE_DROP: u32 = 2;

/// The levels below the title's choice; read at every band the title
/// chooses.
pub fn texture_drop() -> u32 {
    TEXTURE_DROP.load(Relaxed) as u32
}

/// The title's band choice is the layer's: [`ask_texture_drop`] reaches it.
pub fn texture_drop_placed() {
    TEXTURE_DROP_PLACED.store(true, Relaxed);
}

/// The texture detail's line for the menu: empty when it takes effect.
pub fn texture_drop_status() -> String {
    if TEXTURE_DROP_PLACED.load(Relaxed) {
        String::new()
    } else {
        larp_core::i18n::text("status.texture_drop_inactive").to_owned()
    }
}

/// Whether the streamed textures' heaps may grow by `bytes`: the use, with
/// what those heaps grew by since the frame's look, stays at or under the
/// target. With no figures, they may.
pub(crate) fn may_grow(bytes: u64) -> bool {
    figures().is_none_or(|f| {
        f.used
            .checked_add(bytes)
            .is_some_and(|total| total <= f.target())
    })
}

/// Whether a copy of title memory of `bytes` may be made in the card's
/// memory instead of the PC's (`crate::shadow`): with it the use stays
/// under four fifths of the budget. Copies are made as the world loads,
/// before its textures and targets are on the card: the fifth is theirs.
/// With no figures, it may. What was allowed since the frame's look is
/// counted with the use: a load makes many copies between two looks.
pub(crate) fn placement(bytes: u64) -> Option<Placement<'static>> {
    let generation = crate::dlssfg::generated_each() > 0
        || crate::slfg::ready() && crate::dlssfg::asked_count() > 0;
    let Some(mut look) = locked_look() else {
        return Some(Placement {
            account: &LOOK,
            bytes: 0,
        });
    };
    look.reserve_with_generation(bytes, generation)
        .then(|| Placement {
            account: &LOOK,
            bytes,
        })
}

/// Owns only an accounting reservation, never a pool or driver lock. Failed
/// allocations return room; successful allocations transfer it to the observed
/// backing count. Outstanding reservations remain charged across DXGI refreshes.
pub(crate) struct Placement<'a> {
    account: &'a Mutex<Look>,
    bytes: u64,
}
impl Placement<'_> {
    pub(crate) fn commit(mut self) {
        if self.bytes != 0 {
            let mut look = self.account.lock().unwrap_or_else(|e| e.into_inner());
            look.placed -= self.bytes;
            look.committed = look.committed.saturating_add(self.bytes);
            self.bytes = 0;
        }
    }
}
impl Drop for Placement<'_> {
    fn drop(&mut self) {
        if self.bytes != 0 {
            self.account
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .placed -= self.bytes;
        }
    }
}

/// Adapted from VODKA v0.5.2: small cards leave room for frame-generation
/// copies and the provider's allocations, which DXGI counts outside our pools.
fn placement_cap(budget: u64, generation: bool) -> u64 {
    let cap = budget / 10 * 8;
    if generation && budget < SHARE_UNDER {
        cap.saturating_sub(512 << 20)
    } else {
        cap
    }
}

#[cfg(test)]
#[test]
fn frame_generation_headroom_does_not_change_large_card_placement() {
    for budget in [0, 1 << 30, 7 << 30, (10 << 30) - 1] {
        assert_eq!(
            placement_cap(budget, true),
            placement_cap(budget, false).saturating_sub(512 << 20)
        );
    }
    for budget in [10 << 30, 16 << 30, u64::MAX] {
        assert_eq!(placement_cap(budget, true), placement_cap(budget, false));
    }
    let mut look = Look {
        at: None,
        figures: Some(Figures {
            budget: 7 << 30,
            system: 7 << 30,
            used: 0,
        }),
        backing: 0,
        placed: 0,
        committed: 0,
        growth: 0,
        shared: 0,
        pressure: Pressure::Normal,
    };
    let cap = placement_cap(7 << 30, true);
    assert!(look.reserve_with_generation(cap, true));
    assert!(!look.reserve_with_generation(1, true));
    assert_eq!(look.placed, cap);
}

/// Whether the host copies of the title's alias pool share memory as the
/// title's resources share pages (`crate::poolheap`): on a card whose
/// budget is under [`SHARE_UNDER`]. Sharing saves memory and nothing else,
/// so a card with room keeps a host copy of its own for each resource.
/// `LARP_ALIAS_SHARE=1` or `0` says it for the run, whatever the card.
pub(crate) fn share_pool() -> bool {
    static ASKED: std::sync::LazyLock<Option<bool>> =
        std::sync::LazyLock::new(|| match std::env::var("LARP_ALIAS_SHARE").as_deref() {
            Ok("1") => Some(true),
            Ok("0") => Some(false),
            _ => None,
        });
    // By the first figures there are, and then for the run: the budget
    // moves while the title runs, and a pool laid out is not taken apart.
    static BY_BUDGET: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    ASKED.unwrap_or_else(|| match BY_BUDGET.get() {
        Some(&share) => share,
        None => figures().is_some_and(|f| *BY_BUDGET.get_or_init(|| f.budget < SHARE_UNDER)),
    })
}

/// The budget under which the alias pool's host copies share memory
/// ([`share_pool`]): as a Series S, with a host copy each, the layer held
/// 9.4 to 9.7 GB on the card. (The system's budget is under the card's
/// size: a card of 10 GB has about 9.)
const SHARE_UNDER: u64 = 10 << 30;

// What was given up and what went past the target, since the last line.
const LOOKS: usize = 0;
const LOOKS_OVER: usize = 1;
/// Kept textures dropped for the target, and their bytes.
pub(crate) const KEPT_DROPPED: usize = 2;
pub(crate) const KEPT_DROPPED_BYTES: usize = 3;
/// Textures placed in a heap made past the target (no room in the heaps
/// there were), and textures larger than a heap, given one of their own.
pub(crate) const PAST_TARGET: usize = 4;
pub(crate) const OWN_HEAP: usize = 5;
/// Streamed textures placed; those of them placed on 4 KiB, and the bytes
/// that took less than the default alignment would have
/// (`crate::texheap`).
pub(crate) const PLACED: usize = 6;
pub(crate) const PLACED_SMALL: usize = 7;
pub(crate) const PLACED_SMALL_SAVED: usize = 8;
const COUNTS: usize = 9;

static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

#[cfg(test)]
mod reservation_tests {
    use super::*;

    fn snapshot() -> Look {
        Look {
            at: None,
            figures: Some(Figures {
                budget: 100,
                system: 100,
                used: 40,
            }),
            backing: 0,
            placed: 0,
            committed: 0,
            growth: 0,
            shared: 0,
            pressure: Pressure::Normal,
        }
    }

    #[test]
    fn concurrent_reservations_cannot_spend_the_same_snapshot_twice() {
        let snapshot = Mutex::new(snapshot());
        let barrier = std::sync::Barrier::new(32);
        let accepted = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..32)
                .map(|_| {
                    let (snapshot, barrier) = (&snapshot, &barrier);
                    scope.spawn(move || {
                        barrier.wait();
                        snapshot.lock().unwrap().reserve(7)
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|job| usize::from(job.join().unwrap()))
                .sum::<usize>()
        });
        assert_eq!(accepted, 5);
        let snapshot = snapshot.lock().unwrap();
        assert_eq!(snapshot.placed, 35);
        assert!(snapshot.figures.unwrap().used + snapshot.placed <= 80);
    }

    #[test]
    fn rejected_or_overflowing_reservations_do_not_change_the_account() {
        let mut look = snapshot();
        assert!(look.reserve(40));
        assert!(!look.reserve(1));
        assert!(!look.reserve(u64::MAX));
        assert_eq!(look.placed, 40);
        look.figures = Some(Figures {
            budget: u64::MAX,
            system: u64::MAX,
            used: u64::MAX,
        });
        look.placed = 0;
        assert!(!look.reserve(1));
        assert_eq!(look.placed, 0);
        look.figures = None;
        assert!(
            look.reserve(7),
            "preserve upstream's policy when figures are unavailable"
        );
    }

    #[test]
    fn reservations_roll_back_on_failure_and_commit_without_double_counting() {
        let account = Mutex::new(snapshot());
        let reserve = |bytes| {
            account.lock().unwrap().reserve(bytes).then(|| Placement {
                account: &account,
                bytes,
            })
        };
        let first = reserve(30).unwrap();
        assert!(reserve(11).is_none());
        assert_eq!(account.lock().unwrap().placed, 30);
        drop(first);
        assert_eq!(account.lock().unwrap().placed, 0);
        let first = reserve(30).unwrap();
        account.lock().unwrap().growth = 30;
        first.commit();
        assert_eq!(account.lock().unwrap().effective().unwrap().used, 70);
        assert!(reserve(10).is_some());
        assert!(reserve(11).is_none());
    }

    #[test]
    fn other_local_pools_and_pending_allocations_share_the_same_headroom() {
        let mut look = snapshot();
        look.growth = 20; // e.g. an RT allocation since the DXGI snapshot
        assert!(look.reserve(20));
        assert!(!look.reserve(1));
        assert_eq!(look.effective().unwrap().used, 80);
        // Refresh while an allocation is in progress: pending room survives.
        look.figures.as_mut().unwrap().used = 60;
        look.growth = 0;
        look.committed = 0;
        assert!(!look.reserve(1));
        assert_eq!(look.placed, 20);
    }

    #[test]
    fn pressure_uses_hysteresis_and_reacts_to_shared_memory_growth() {
        let mut f = Figures {
            budget: 8 << 30,
            system: 8 << 30,
            used: 0,
        };
        let target = f.target();
        let reserve = f.reserve();
        f.used = target - reserve;
        assert_eq!(
            pressure_after(Pressure::Normal, f, false),
            Pressure::Elevated
        );
        f.used -= 1;
        assert_eq!(pressure_after(Pressure::Normal, f, false), Pressure::Normal);
        assert_eq!(
            pressure_after(Pressure::Elevated, f, false),
            Pressure::Elevated
        );
        f.used = target - reserve / 2;
        assert_eq!(
            pressure_after(Pressure::Normal, f, true),
            Pressure::Critical
        );
        f.used = target - reserve * 2 - 1;
        assert_eq!(
            pressure_after(Pressure::Critical, f, false),
            Pressure::Normal
        );
    }
}

/// Counts `n` of `what` (one of the constants above).
pub(crate) fn add(what: usize, n: u64) {
    COUNT[what].fetch_add(n, Relaxed);
}

/// The budget's part of the account's line (`crate::hostmem` `line`), with
/// `kept` bytes of kept textures and the account `a`; the counts are since
/// the last call.
pub(crate) fn line(a: &crate::hostmem::Account, kept: u64) -> String {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].swap(0, Relaxed));
    let mb = |b: u64| b >> 20;
    let Some(f) = figures() else {
        return "; the card's budget: the system reports no figures, so nothing is bounded"
            .to_owned();
    };
    let mut by = [0u64; CLASSES.len()];
    for (pool, bytes) in a.largest(crate::hostmem::Place::Card) {
        by[class(pool) as usize] += bytes;
    }
    // The kept textures are the streamed pool's cache; the heaps' free
    // space is nobody's.
    let kept = kept.min(by[Class::TitleDemand as usize]);
    by[Class::TitleDemand as usize] -= kept;
    by[Class::Cache as usize] += kept + a.free[crate::hostmem::Place::Card as usize];
    let named: u64 = by.iter().sum();
    by[Class::Required as usize] += f.used.saturating_sub(named);
    let classes = CLASSES
        .iter()
        .map(|&(class, name)| format!("{name} {}", mb(by[class as usize])))
        .collect::<Vec<_>>()
        .join(", ");
    let heaps = crate::texheap::blocks().map_or(String::new(), |[blocks, pooled, all]| {
        format!(
            "; the streamed textures' heaps: {blocks} of {} MB, {} MB in heaps of one texture",
            mb(crate::texheap::BLOCK),
            mb(all.saturating_sub(pooled))
        )
    });
    format!(
        "; the card's budget: target {} of a budget of {}{}, the use {} it by {}; by class: {classes} (what no pool names \
         is with the required){heaps}; since the last line: {} of {} looks over the target, {} kept textures dropped for \
         it ({} MB), {} textures placed in a heap made past it, {} given a heap of their own; of {} streamed textures \
         placed {} on 4 KiB, {} MB less than at 64 KiB",
        mb(f.target()),
        mb(f.budget),
        if f.budget < f.system {
            " (--card-budget)"
        } else {
            ""
        },
        if f.used > f.target() { "over" } else { "under" },
        mb(f.used.abs_diff(f.target())),
        c[LOOKS_OVER],
        c[LOOKS],
        c[KEPT_DROPPED],
        mb(c[KEPT_DROPPED_BYTES]),
        c[PAST_TARGET],
        c[OWN_HEAP],
        c[PLACED],
        c[PLACED_SMALL],
        mb(c[PLACED_SMALL_SAVED]),
    )
}
