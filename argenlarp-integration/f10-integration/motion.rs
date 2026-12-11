//! Bounded, interruptible native transitions. Time is supplied by the owner.
use super::tokens;

#[derive(Clone, Copy, Debug)]
pub struct Value {
    from: f32,
    target: f32,
    elapsed: f32,
    duration: f32,
}
impl Value {
    pub const fn new(value: f32) -> Self {
        Self {
            from: value,
            target: value,
            elapsed: 0.0,
            duration: 0.0,
        }
    }
    pub fn get(&self) -> f32 {
        if self.duration <= 0.0 {
            return self.target;
        }
        let x = (self.elapsed / self.duration).clamp(0.0, 1.0);
        // Shared strong ease-out: cubic-bezier(0.23, 1, 0.32, 1).
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..12 {
            let t = (lo + hi) * 0.5;
            let u = 1.0 - t;
            let bx = 3.0 * u * u * t * 0.23 + 3.0 * u * t * t * 0.32 + t * t * t;
            if bx < x {
                lo = t;
            } else {
                hi = t;
            }
        }
        let t = if x <= 0.0 {
            0.0
        } else if x >= 1.0 {
            1.0
        } else {
            (lo + hi) * 0.5
        };
        self.from + (self.target - self.from) * (1.0 - (1.0 - t).powi(3))
    }
    pub fn target(&mut self, to: f32, duration_ms: f32, reduced: bool) {
        if reduced {
            self.from = to;
            self.target = to;
            self.elapsed = 0.0;
            self.duration = 0.0;
            return;
        }
        if self.target == to {
            return;
        }
        self.from = self.get();
        self.target = to;
        self.elapsed = 0.0;
        self.duration = if reduced {
            0.0
        } else {
            duration_ms.max(0.0) / 1000.0
        };
    }
    pub fn advance(&mut self, seconds: f32) -> f32 {
        if seconds.is_finite() {
            self.elapsed = (self.elapsed + seconds.max(0.0)).min(self.duration);
        }
        self.get()
    }
    pub fn moving(&self) -> bool {
        self.elapsed < self.duration
    }
    pub fn settle(&mut self) {
        self.elapsed = self.duration;
    }
}

#[derive(Debug)]
pub struct Visibility {
    pub value: Value,
    pub open: bool,
}
impl Default for Visibility {
    fn default() -> Self {
        Self {
            value: Value::new(0.0),
            open: false,
        }
    }
}
impl Visibility {
    pub fn set(&mut self, open: bool, reduced: bool) {
        self.open = open;
        self.value.target(
            if open { 1.0 } else { 0.0 },
            if open {
                tokens::PANEL_ENTER_MS
            } else {
                tokens::PANEL_EXIT_MS
            },
            reduced,
        );
    }
    pub fn interactive(&self) -> bool {
        self.open
    }
    pub fn shown(&self) -> bool {
        self.open || self.value.get() > 0.0
    }
}

#[derive(Default, Debug)]
pub struct Edge {
    down: bool,
    armed: bool,
}
impl Edge {
    pub fn sample(&mut self, down: bool, focused: bool) -> bool {
        if !focused {
            self.down = down;
            self.armed = false;
            return false;
        }
        if !down {
            self.armed = true;
        }
        let pressed = down && !self.down && self.armed;
        self.down = down;
        pressed
    }
}

pub fn reduced() -> bool {
    #[cfg(windows)]
    unsafe {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(a: u32, b: u32, c: *mut std::ffi::c_void, d: u32) -> i32;
        }
        let mut enabled = 1i32;
        if SystemParametersInfoW(0x1042, 0, (&mut enabled as *mut i32).cast(), 0) != 0 {
            return enabled == 0;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rapid_reversal_1000_cycles_converges_and_never_keeps_input() {
        let mut v = Visibility::default();
        for _ in 0..1000 {
            v.set(true, false);
            v.value.advance(0.016);
            let before = v.value.get();
            v.set(false, false);
            assert!((before - v.value.get()).abs() < 0.0001);
            assert!(!v.interactive());
            v.value.advance(0.004);
            v.set(true, false);
            v.value.advance(1.0);
            assert_eq!(v.value.get(), 1.0);
            v.set(false, false);
            v.value.advance(1.0);
            assert!(!v.shown());
            assert_eq!(v.value.get(), 0.0);
        }
    }
    #[test]
    fn durations_are_frame_rate_independent_and_reduced_motion_settles() {
        for hz in [30, 60, 144, 240] {
            let mut v = Visibility::default();
            v.set(true, false);
            for _ in 0..hz {
                v.value.advance(1.0 / hz as f32);
            }
            assert_eq!(v.value.get(), 1.0);
            v.set(false, true);
            assert!(!v.shown());
        }
    }
    #[test]
    fn held_keys_and_focus_recovery_do_not_repeat() {
        let mut e = Edge::default();
        assert!(!e.sample(false, true));
        assert!(e.sample(true, true));
        for _ in 0..100 {
            assert!(!e.sample(true, true));
        }
        assert!(!e.sample(true, false));
        assert!(!e.sample(true, true));
        assert!(!e.sample(false, true));
        assert!(e.sample(true, true));
    }
    #[test]
    fn reduced_motion_interrupts_an_already_active_transition() {
        let mut v = Visibility::default();
        v.set(true, false);
        v.value.advance(0.016);
        v.set(true, true);
        assert_eq!(v.value.get(), 1.0);
        assert!(!v.value.moving());
    }
}
