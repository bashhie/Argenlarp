//! Native adaptations of React Bits AnimatedContent, FadeContent, AnimatedList,
//! GlareHover and SpotlightCard. See docs/third-party/react-bits.md for source
//! references and notices. Only constants change during a transition: the menu
//! bitmap and the existing blend pass are reused, including generated presents.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policy {
    #[default]
    Full,
    Reduced,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub page: usize,
    pub selection: usize,
    /// Focus bounds in the menu's 1920 × 1080 reference coordinates.
    pub focus: [f32; 4],
    pub policy: Policy,
}

struct Motion {
    target: Target,
    opened: Instant,
    visibility_from: f32,
    closing: bool,
    section: Instant,
    focus_at: Instant,
    focus_from: [f32; 4],
}

static MOTION: Mutex<Option<Motion>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);
const ENTER: Duration = Duration::from_millis(200);
const EXIT: Duration = Duration::from_millis(160);
const SECTION: Duration = Duration::from_millis(180);
const FEEDBACK: Duration = Duration::from_millis(160);

/// The strong ease-out token, cubic-bezier(0.23, 1, 0.32, 1).
/// Solve x first; using elapsed time as the Bézier parameter changes the curve.
fn ease(elapsed: Duration, duration: Duration) -> f32 {
    if duration.is_zero() || elapsed >= duration {
        return 1.0;
    }
    if elapsed.is_zero() {
        return 0.0;
    }
    let x = elapsed.as_secs_f32() / duration.as_secs_f32();
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..12 {
        let t = (low + high) * 0.5;
        let u = 1.0 - t;
        let at = 3.0 * u * u * t * 0.23 + 3.0 * u * t * t * 0.32 + t * t * t;
        if at < x { low = t } else { high = t }
    }
    let t = (low + high) * 0.5;
    1.0 - (1.0 - t).powi(3)
}

impl Motion {
    fn duration(&self) -> Duration {
        match self.target.policy {
            Policy::Off => Duration::ZERO,
            Policy::Reduced => Duration::from_millis(90),
            Policy::Full if self.closing => EXIT,
            Policy::Full => ENTER,
        }
    }

    fn visibility(&self, now: Instant) -> f32 {
        let end = if self.closing { 0.0 } else { 1.0 };
        self.visibility_from
            + (end - self.visibility_from) * ease(now - self.opened, self.duration())
    }

    fn focus(&self, now: Instant) -> [f32; 4] {
        let t = if self.target.policy == Policy::Full {
            ease(now - self.focus_at, FEEDBACK)
        } else {
            1.0
        };
        std::array::from_fn(|i| {
            self.focus_from[i] + (self.target.focus[i] - self.focus_from[i]) * t
        })
    }
}

pub fn publish(target: Target) {
    let now = Instant::now();
    let mut motion = MOTION.lock().unwrap_or_else(|e| e.into_inner());
    ACTIVE.store(true, Ordering::Release);
    match motion.as_mut() {
        Some(m) => {
            if m.closing {
                m.visibility_from = m.visibility(now);
                m.opened = now;
                m.closing = false;
            }
            if m.target.page != target.page {
                m.section = now;
                m.focus_from = target.focus;
            } else if m.target.focus != target.focus || m.target.selection != target.selection {
                m.focus_from = m.focus(now);
                m.focus_at = now;
            }
            m.target = target;
        }
        None => {
            *motion = Some(Motion {
                target,
                opened: now,
                visibility_from: 0.0,
                closing: false,
                section: now,
                focus_at: now,
                focus_from: target.focus,
            })
        }
    }
}

/// Retain only the completed bitmap for the short exit. No painter survives.
pub(super) fn close() -> bool {
    let mut motion = MOTION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(m) = motion.as_mut() else {
        return false;
    };
    let now = Instant::now();
    m.visibility_from = m.visibility(now);
    m.opened = now;
    m.closing = true;
    true
}

pub(super) fn clear() {
    let mut motion = MOTION.lock().unwrap_or_else(|e| e.into_inner());
    *motion = None;
    ACTIVE.store(false, Ordering::Release);
}

pub(super) fn finish_close() {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let mut motion = MOTION.lock().unwrap_or_else(|e| e.into_inner());
    if motion
        .as_ref()
        .is_some_and(|m| m.closing && m.opened.elapsed() >= m.duration())
    {
        // Keep publication and final hiding ordered. The painter never takes
        // CHANGING before this lock, so reopening cannot lose its new bitmap.
        super::take_away(super::Place::Middle);
        *motion = None;
        ACTIVE.store(false, Ordering::Release);
    }
}

/// opacity, scale, translation Y, section alpha; focus rect; glint, section Y,
/// reference width/height. Neutral constants also serve the unrelated F9 HUD.
pub(super) fn sample(menu: bool) -> [f32; 12] {
    let neutral = [
        1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1920.0, 1080.0,
    ];
    if !menu {
        return neutral;
    }
    let motion = MOTION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(m) = motion.as_ref() else {
        return neutral;
    };
    let now = Instant::now();
    let opacity = m.visibility(now);
    let full = m.target.policy == Policy::Full;
    let section = if full {
        ease(now - m.section, SECTION)
    } else {
        1.0
    };
    let focus = m.focus(now);
    let glint = if full && now - m.focus_at < FEEDBACK {
        (now - m.focus_at).as_secs_f32() / FEEDBACK.as_secs_f32()
    } else {
        -1.0
    };
    [
        opacity,
        if full { 0.97 + 0.03 * opacity } else { 1.0 },
        if full { 12.0 * (1.0 - opacity) } else { 0.0 },
        0.65 + 0.35 * section,
        focus[0],
        focus[1],
        focus[2],
        focus[3],
        glint,
        if full { 8.0 * (1.0 - section) } else { 0.0 },
        1920.0,
        1080.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_are_bounded_and_interrupt_from_the_current_value() {
        let now = Instant::now();
        let mut m = Motion {
            target: Target {
                page: 0,
                selection: 0,
                focus: [1.0, 2.0, 3.0, 4.0],
                policy: Policy::Full,
            },
            opened: now,
            visibility_from: 0.0,
            closing: false,
            section: now,
            focus_at: now,
            focus_from: [0.0; 4],
        };
        assert_eq!(m.visibility(now), 0.0);
        assert_eq!(m.visibility(now + ENTER), 1.0);
        let interrupted = now + Duration::from_millis(50);
        let value = m.visibility(interrupted);
        assert!((0.0..1.0).contains(&value));
        m.visibility_from = value;
        m.opened = interrupted;
        m.closing = true;
        assert_eq!(m.visibility(interrupted), value);
        assert_eq!(m.visibility(interrupted + EXIT), 0.0);
        for policy in [Policy::Reduced, Policy::Off] {
            m.target.policy = policy;
            assert_eq!(m.focus(now), m.target.focus);
        }
        assert_eq!(m.duration(), Duration::ZERO);
    }

    #[test]
    fn easing_is_monotonic_and_finishes_exactly() {
        let values: Vec<_> = (0..=200)
            .map(|ms| ease(Duration::from_millis(ms), ENTER))
            .collect();
        assert!(values.windows(2).all(|v| v[0] <= v[1]));
        assert_eq!(values[200], 1.0);
        assert_eq!(ease(Duration::ZERO, Duration::ZERO), 1.0);
    }
}
