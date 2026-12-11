//! Cached native animation layers. Glyphs are rasterized on content changes only.
//! All per-tick work reuses owned pixels; no timers, GPU resources, or input ownership.
use super::{
    appearance::{Control, Line, View, visible_rows},
    motion::Value,
    tokens as t,
};

#[derive(Clone)]
struct Widget {
    label: String,
    y: f32,
    slider: bool,
    value: Value,
}
pub struct Compositor {
    w: u32,
    h: u32,
    final_pixels: Vec<[u8; 4]>,
    previous: Vec<[u8; 4]>,
    output: Vec<[u8; 4]>,
    section: Value,
    rail: Value,
    hover: Value,
    press: Value,
    changed: Value,
    widgets: Vec<Widget>,
    domain: usize,
    tab: usize,
    popup: bool,
    popup_before: bool,
    section_move: bool,
    pointer: Option<(f32, f32)>,
    down: bool,
    hover_box: Option<[f32; 4]>,
}
impl Compositor {
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            final_pixels: Vec::new(),
            previous: Vec::new(),
            output: Vec::new(),
            section: Value::new(1.0),
            rail: Value::new(266.0),
            hover: Value::new(0.0),
            press: Value::new(0.0),
            changed: Value::new(1.0),
            widgets: Vec::new(),
            domain: usize::MAX,
            tab: usize::MAX,
            popup: false,
            popup_before: false,
            section_move: false,
            pointer: None,
            down: false,
            hover_box: None,
        }
    }
    pub fn set(&mut self, pixels: Vec<[u8; 4]>, v: &View, reduced: bool) {
        let first = self.final_pixels.is_empty();
        self.previous.resize(pixels.len(), [0; 4]);
        if !first {
            self.previous.copy_from_slice(&self.output);
        } else {
            self.previous.copy_from_slice(&pixels);
        }
        self.final_pixels = pixels;
        self.output.resize(self.final_pixels.len(), [0; 4]);
        self.output.copy_from_slice(&self.final_pixels);
        self.section_move = !first && (self.domain != v.domain || self.tab != v.tab);
        self.domain = v.domain;
        self.tab = v.tab;
        self.popup_before = self.popup;
        self.popup = v.choosing.is_some();
        self.section = Value::new(if first { 1.0 } else { 0.0 });
        self.section.target(
            1.0,
            if self.section_move {
                t::SECTION_MS
            } else if self.popup != self.popup_before {
                t::DROPDOWN_MS
            } else {
                t::CONTROL_MS
            },
            reduced,
        );
        let rows = visible_rows(v);
        let rail = rows.get(v.picked).map_or(266.0, |p| p.0 + 4.0);
        if first {
            self.rail = Value::new(rail);
        } else {
            self.rail.target(rail, t::CONTROL_MS, reduced);
        }
        let old = std::mem::take(&mut self.widgets);
        for (i, line) in v.lines.iter().enumerate() {
            let Line::Row { label, control, .. } = line else {
                continue;
            };
            let (slider, target) = match control {
                Control::Switch(on) => (false, if *on { 1.0 } else { 0.0 }),
                Control::Slider { position, steps } => (
                    true,
                    *position as f32 / steps.saturating_sub(1).max(1) as f32,
                ),
                _ => continue,
            };
            let (a, b) = rows[i];
            if a < 266.0 || b > 866.0 {
                continue;
            }
            let mut value = old
                .iter()
                .find(|w| w.label == *label)
                .map_or(Value::new(target), |w| w.value);
            value.target(target, t::CONTROL_MS, reduced);
            self.widgets.push(Widget {
                label: label.clone(),
                y: a,
                slider,
                value,
            });
        }
        self.changed = Value::new(0.0);
        self.changed.target(1.0, t::SECTION_MS, reduced);
    }
    pub fn pointer(&mut self, p: Option<(f32, f32)>, down: bool, v: &View, reduced: bool) {
        self.pointer = p;
        self.down = down;
        let hit = p.and_then(|(x, y)| {
            if (962.0..1002.0).contains(&y) {
                for (a, b) in [(1110.0, 1300.0), (1320.0, 1580.0), (1600.0, 1768.0)] {
                    if (a..b).contains(&x) {
                        return Some([a, 962.0, b - a, 40.0]);
                    }
                }
            }
            if (148.0..436.0).contains(&x) && (254.0..662.0).contains(&y) {
                let n = ((y - 254.0) / 68.0).floor();
                return Some([148.0, 254.0 + n * 68.0, 288.0, 56.0]);
            }
            if (472.0..1768.0).contains(&x) && (202.0..244.0).contains(&y) {
                let w = 1296.0 / v.tabs.len().max(1) as f32;
                return Some([472.0 + ((x - 472.0) / w).floor() * w, 202.0, w - 6.0, 42.0]);
            }
            if (482.0..1318.0).contains(&x) {
                for (a, b) in visible_rows(v) {
                    if a >= 266.0 && b <= 866.0 && (a + 4.0..b - 4.0).contains(&y) {
                        return Some([482.0, a + 4.0, 836.0, b - a - 8.0]);
                    }
                }
            }
            None
        });
        if hit != self.hover_box {
            self.hover = Value::new(0.0);
            self.hover_box = hit;
        }
        self.hover.target(
            if hit.is_some() { 1.0 } else { 0.0 },
            t::CONTROL_MS,
            reduced,
        );
        self.press.target(
            if down && hit.is_some() { 1.0 } else { 0.0 },
            100.0,
            reduced,
        );
    }
    pub fn moving(&self) -> bool {
        self.section.moving()
            || self.rail.moving()
            || self.hover.moving()
            || self.press.moving()
            || self.changed.moving()
            || self.widgets.iter().any(|w| w.value.moving())
    }
    fn geo(&self) -> (f32, f32, f32) {
        let k = (self.w as f32 / 1920.0).min(self.h as f32 / 1080.0);
        (
            k,
            (self.w as f32 - 1920.0 * k) * 0.5,
            (self.h as f32 - 1080.0 * k) * 0.5,
        )
    }
    pub fn advance(&mut self, dt: f32, reduced: bool) -> &[[u8; 4]] {
        if self.final_pixels.is_empty() {
            return &self.output;
        }
        if reduced {
            self.section.settle();
            self.rail.settle();
            self.hover.settle();
            self.press.settle();
            self.changed.settle();
            for widget in &mut self.widgets {
                widget.value.settle();
            }
        }
        self.section.advance(dt);
        self.rail.advance(dt);
        self.hover.advance(dt);
        self.press.advance(dt);
        self.changed.advance(dt);
        self.output.copy_from_slice(&self.final_pixels);
        let p = self.section.get();
        let (k, ox, oy) = self.geo();
        let w = self.w as usize;
        let h = self.h as usize;
        if p < 1.0 {
            let shift = if self.section_move && !reduced {
                ((1.0 - p) * 8.0 * k).round() as i32
            } else {
                0
            };
            let (x0, x1) = (
                (ox + 472.0 * k).round() as usize,
                (ox + 1768.0 * k).round() as usize,
            );
            let (y0, y1) = (
                (oy + 258.0 * k).round() as usize,
                (oy + 930.0 * k).round() as usize,
            );
            for y in y0..y1.min(h) {
                for x in x0..x1.min(w) {
                    let i = y * w + x;
                    let source = (y as i32 - shift).clamp(y0 as i32, y1.saturating_sub(1) as i32)
                        as usize
                        * w
                        + x;
                    let q = p;
                    for ch in 0..4 {
                        self.output[i][ch] = (self.previous[i][ch] as f32 * (1.0 - q)
                            + self.final_pixels[source][ch] as f32 * q)
                            .round() as u8;
                    }
                }
            }
            // The saved / pending status also fades between its real snapshots.
            let x0 = (ox + 1420.0 * k) as usize;
            let x1 = (ox + 1764.0 * k) as usize;
            for y in (oy + 90.0 * k) as usize..((oy + 139.0 * k) as usize).min(h) {
                for x in x0..x1.min(w) {
                    let i = y * w + x;
                    for ch in 0..4 {
                        self.output[i][ch] = (self.previous[i][ch] as f32 * (1.0 - p)
                            + self.final_pixels[i][ch] as f32 * p)
                            .round() as u8;
                    }
                }
            }
        }
        // AnimatedList's rail follows the actual selected row rather than teleporting.
        if self.rail.get() >= 266.0 && self.rail.get() + 65.0 <= 880.0 {
            Self::fill(
                &mut self.output,
                self.w,
                self.h,
                [482.0, self.rail.get() + 9.0, 3.0, 44.0],
                t::SECONDARY,
                1.0,
                (k, ox, oy),
            );
        }
        for widget in &mut self.widgets {
            let p = widget.value.advance(dt);
            let y = widget.y;
            if widget.slider {
                Self::fill(
                    &mut self.output,
                    self.w,
                    self.h,
                    [991.0, y + 39.0, 300.0, 23.0],
                    t::RAISED,
                    1.0,
                    (k, ox, oy),
                );
                Self::fill(
                    &mut self.output,
                    self.w,
                    self.h,
                    [1000.0, y + 47.0, 280.0, 4.0],
                    t::BORDER,
                    1.0,
                    (k, ox, oy),
                );
                Self::fill(
                    &mut self.output,
                    self.w,
                    self.h,
                    [1000.0, y + 47.0, 280.0 * p, 4.0],
                    t::SECONDARY,
                    1.0,
                    (k, ox, oy),
                );
                Self::disc(
                    &mut self.output,
                    self.w,
                    self.h,
                    1000.0 + 280.0 * p,
                    y + 49.0,
                    7.0,
                    t::TEXT,
                    (k, ox, oy),
                );
            } else {
                let color = blend_rgb(t::BORDER, t::ACCENT, p);
                Self::capsule(
                    &mut self.output,
                    self.w,
                    self.h,
                    [1210.0, y + 20.0, 72.0, 34.0],
                    color,
                    (k, ox, oy),
                );
                Self::disc(
                    &mut self.output,
                    self.w,
                    self.h,
                    1227.0 + 38.0 * p,
                    y + 37.0,
                    12.0,
                    blend_rgb(t::TEXT, t::INK, p),
                    (k, ox, oy),
                );
            }
        }
        if let Some([x, y, wide, high]) = self.hover_box {
            let hover = self.hover.get();
            let press = self.press.get();
            // SpotlightCard / GlareHover: bounded edge light and visible pressure.
            for (r, a) in [
                ([x + 10.0, y, wide - 20.0, 1.5], hover * 0.7),
                ([x + 10.0, y + high - 1.5, wide - 20.0, 1.5], hover * 0.4),
            ] {
                Self::fill(
                    &mut self.output,
                    self.w,
                    self.h,
                    r,
                    t::SECONDARY,
                    a,
                    (k, ox, oy),
                );
            }
            if press > 0.0 {
                Self::fill(
                    &mut self.output,
                    self.w,
                    self.h,
                    [x + 3.0, y + 3.0, wide - 6.0, high - 6.0],
                    t::INK,
                    0.2 * press,
                    (k, ox, oy),
                );
            }
            if !reduced && self.hover.moving() {
                let gx = x + wide * hover;
                Self::fill(
                    &mut self.output,
                    self.w,
                    self.h,
                    [gx, y + 2.0, 2.0, high - 4.0],
                    t::SECONDARY,
                    0.2 * (1.0 - hover),
                    (k, ox, oy),
                );
            }
        }
        &self.output
    }
    fn fill(
        out: &mut [[u8; 4]],
        w: u32,
        h: u32,
        r: [f32; 4],
        col: t::Rgb,
        alpha: f32,
        (k, ox, oy): (f32, f32, f32),
    ) {
        let [x, y, wide, high] = r;
        let (x0, x1) = (
            (ox + x * k).max(0.0) as usize,
            (ox + (x + wide) * k).max(0.0) as usize,
        );
        let rgb = [col.0, col.1, col.2];
        for y in ((oy + y * k).max(0.0) as usize)
            ..((oy + (y + high) * k).max(0.0) as usize).min(h as usize)
        {
            for x in x0..x1.min(w as usize) {
                let p = &mut out[y * w as usize + x];
                for n in 0..3 {
                    p[n] = (p[n] as f32 * (1.0 - alpha) + rgb[n] as f32 * alpha).round() as u8;
                }
            }
        }
    }
    fn disc(
        out: &mut [[u8; 4]],
        w: u32,
        h: u32,
        x: f32,
        y: f32,
        r: f32,
        col: t::Rgb,
        geo: (f32, f32, f32),
    ) {
        Self::capsule(out, w, h, [x - r, y - r, r * 2.0, r * 2.0], col, geo);
    }
    fn capsule(
        out: &mut [[u8; 4]],
        w: u32,
        h: u32,
        rect: [f32; 4],
        col: t::Rgb,
        (k, ox, oy): (f32, f32, f32),
    ) {
        let [x, y, wide, high] = rect;
        let radius = high * 0.5;
        let rgb = [col.0, col.1, col.2];
        for yy in ((oy + y * k - 1.0).max(0.0) as usize)
            ..((oy + (y + high) * k + 1.0) as usize).min(h as usize)
        {
            for xx in ((ox + x * k - 1.0).max(0.0) as usize)
                ..((ox + (x + wide) * k + 1.0) as usize).min(w as usize)
            {
                let px = (xx as f32 + 0.5 - ox) / k;
                let py = (yy as f32 + 0.5 - oy) / k;
                let cx = px.clamp(x + radius, x + wide - radius);
                let cy = y + radius;
                let alpha = (0.5 - (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - radius) * k)
                    .clamp(0.0, 1.0);
                let p = &mut out[yy * w as usize + xx];
                for n in 0..3 {
                    p[n] = (p[n] as f32 * (1.0 - alpha) + rgb[n] as f32 * alpha).round() as u8;
                }
            }
        }
    }
}
fn blend_rgb(a: t::Rgb, b: t::Rgb, p: f32) -> t::Rgb {
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * p).round() as u8;
    (mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_animation_retargets_without_allocating_or_repainting_glyphs() {
        let mut v = super::super::tests::sample_view();
        v.lines = vec![Line::Row {
            label: "Toggle".into(),
            value: "On".into(),
            values: vec![],
            control: Control::Switch(true),
            dim: false,
            pending: false,
        }];
        v.picked = 0;
        let mut fx = Compositor::new(640, 360);
        let (_, _, pixels) = super::super::appearance::paint(&v, 640, 360).unwrap();
        fx.set(pixels, &v, false);
        fx.advance(1.0, false);
        if let Line::Row { control, .. } = &mut v.lines[0] {
            *control = Control::Switch(false);
        }
        let (_, _, pixels) = super::super::appearance::paint(&v, 640, 360).unwrap();
        fx.set(pixels, &v, false);
        let ptr = fx.output.as_ptr();
        let start = fx.advance(0.0, false).to_vec();
        let middle = fx.advance(0.04, false).to_vec();
        assert_ne!(start, middle, "the actual painted switch must move");
        assert_eq!(
            ptr,
            fx.output.as_ptr(),
            "ticks reuse the same pixel storage"
        );
        let before = fx.widgets[0].value.get();
        if let Line::Row { control, .. } = &mut v.lines[0] {
            *control = Control::Switch(true);
        }
        let (_, _, pixels) = super::super::appearance::paint(&v, 640, 360).unwrap();
        fx.set(pixels, &v, false);
        assert!((before - fx.widgets[0].value.get()).abs() < 0.001);
        fx.advance(1.0, false);
        assert!(!fx.moving());
    }
}
