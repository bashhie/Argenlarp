//! The actual F9 and compiler surfaces. Also used, unchanged, by the native preview.
use super::{appearance::Canvas, tokens as t};

#[derive(Clone, Default)]
pub struct Metric {
    pub label: String,
    pub value: String,
    pub color: Option<t::Rgb>,
}
#[derive(Clone, Default)]
pub struct Diagnostics {
    pub fps: String,
    pub frame_time: String,
    pub displayed: Option<String>,
    pub compact: bool,
    pub frame: Vec<Metric>,
    pub memory: Vec<Metric>,
    pub pipelines: Vec<Metric>,
    pub graph: Vec<(f32, bool)>,
    pub pools: Vec<(String, String, f32, t::Rgb)>,
    pub memory_parts: Vec<(f32, t::Rgb)>,
    pub budget_mark: Option<f32>,
}
pub fn diagnostic_size(v: &Diagnostics) -> (u32, u32) {
    if v.compact {
        return (568, 214);
    }
    // Every diagnostic is retained; the window-fit scale handles many memory pools.
    let left = 334 + v.frame.len().div_ceil(2) as u32 * 56;
    let right = 278
        + v.memory.len() as u32 * 26
        + v.pools.len() as u32 * 29
        + v.pipelines.len() as u32 * 26;
    (720, left.max(right).max(520) + 50)
}

struct Ui {
    c: Canvas,
    s: f32,
}
impl Ui {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: t::Rgb) {
        self.c.round_rect(
            x * self.s,
            y * self.s,
            (x + w) * self.s,
            (y + h) * self.s,
            10.0 * self.s,
            col,
            1.0,
        );
    }
    fn text(&mut self, x: f32, y: f32, text: &str, px: f32, col: t::Rgb, strong: bool) {
        self.c.text(
            x * self.s,
            y * self.s,
            text,
            (
                if strong { t::HEAD_FACE } else { t::BODY_FACE },
                (px * self.s).round().max(8.0) as u32,
                if strong { 600 } else { 400 },
            ),
            col,
        );
    }
    fn right(&mut self, x: f32, y: f32, text: &str, px: f32, col: t::Rgb) {
        self.c.text_right(
            x * self.s,
            y * self.s,
            text,
            (t::BODY_FACE, (px * self.s).round().max(8.0) as u32, 500),
            col,
        );
    }
    fn fit(&mut self, text: &str, px: f32, room: f32) -> String {
        self.c.fitted(
            text,
            (t::BODY_FACE, (px * self.s).round().max(8.0) as u32, 400),
            room * self.s,
        )
    }
    fn rule(&mut self, x: f32, y: f32, w: f32, col: t::Rgb) {
        self.c.rect(
            x * self.s,
            y * self.s,
            (x + w) * self.s,
            (y + 1.0) * self.s,
            col,
            1.0,
            true,
        );
    }
    fn icon(&mut self, n: usize, x: f32, y: f32, px: f32, col: t::Rgb) {
        self.c.icon(n, x * self.s, y * self.s, px * self.s, col);
    }
    fn badge(&mut self, x: f32, y: f32, label: &str, col: t::Rgb) {
        self.rect(x, y, 86.0, 24.0, t::RAISED);
        self.c
            .disc((x + 11.0) * self.s, (y + 12.0) * self.s, 3.0 * self.s, col);
        self.text(x + 21.0, y + 13.0, label, 10.0, col, true);
    }
    fn rows(&mut self, items: &[Metric], x: f32, mut y: f32, w: f32) -> f32 {
        for m in items {
            let label = self.fit(&m.label, 12.0, w * 0.54);
            self.text(x, y, &label, 12.0, t::MUTED, false);
            let value = self.fit(&m.value, 12.0, w * 0.53);
            self.right(x + w, y, &value, 12.0, m.color.unwrap_or(t::TEXT));
            y += 26.0;
        }
        y
    }
}
pub fn diagnostics(v: &Diagnostics, scale: f32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    let (bw, bh) = diagnostic_size(v);
    let (w, h) = (
        (bw as f32 * scale).round().max(1.0) as u32,
        (bh as f32 * scale).round().max(1.0) as u32,
    );
    let mut u = Ui {
        c: Canvas::new(w, h, false)?,
        s: scale,
    };
    u.c.rect(0.0, 0.0, w as f32, h as f32, t::BACKGROUND, 1.0, true);
    u.c.round_border(
        scale,
        scale,
        w as f32 - scale,
        h as f32 - scale,
        14.0 * scale,
        t::BORDER,
        1.0,
    );
    u.rule(24.0, 3.0, 80.0, t::ACCENT);
    u.icon(2, 24.0, 23.0, 22.0, t::ACCENT);
    u.text(58.0, 27.0, "ARGENLARP", 18.0, t::TEXT, true);
    u.text(58.0, 46.0, "RUNTIME MONITOR", 10.0, t::MUTED, false);
    let idle = v.fps == "-" || v.fps.is_empty();
    u.badge(
        bw as f32 - 112.0,
        23.0,
        if idle { "WAITING" } else { "LIVE" },
        if idle { t::WARNING } else { t::SECONDARY },
    );
    u.rule(24.0, 64.0, bw as f32 - 48.0, t::BORDER);
    if v.compact {
        u.rect(20.0, 80.0, 246.0, 91.0, t::SURFACE);
        u.text(36.0, 99.0, "NATIVE FRAME RATE", 10.0, t::MUTED, false);
        u.text(
            34.0,
            140.0,
            if idle { "—" } else { &v.fps },
            44.0,
            t::ACCENT,
            true,
        );
        u.text(164.0, 142.0, "FPS", 12.0, t::MUTED, true);
        u.rect(278.0, 80.0, 270.0, 91.0, t::SURFACE);
        u.text(294.0, 99.0, "FRAME TIME", 10.0, t::MUTED, false);
        u.text(294.0, 136.0, &v.frame_time, 26.0, t::TEXT, true);
        if let Some(m) = v.frame.first() {
            u.text(
                294.0,
                157.0,
                &format!("{}  {}", m.label, m.value),
                11.0,
                t::SECONDARY,
                false,
            );
        }
        u.text(
            24.0,
            193.0,
            if idle {
                "Collecting native frames · gameplay can continue"
            } else {
                "F9  Details  →  Hidden     •     F10  Settings"
            },
            11.0,
            t::MUTED,
            false,
        );
        return Some((w, h, u.c.finish()));
    }
    // Real navigation state reflects F9's existing Compact → Details → Hidden cycle.
    u.text(24.0, 85.0, "COMPACT", 10.0, t::FAINT, true);
    u.rect(104.0, 72.0, 126.0, 26.0, t::RAISED);
    u.text(119.0, 86.0, "DIAGNOSTICS", 10.0, t::ACCENT, true);
    u.right(696.0, 85.0, "F9  NEXT   /   F10  SETTINGS", 10.0, t::MUTED);
    u.rect(20.0, 112.0, 328.0, 120.0, t::SURFACE);
    u.text(
        36.0,
        134.0,
        "01  /  NATIVE PERFORMANCE",
        10.0,
        t::MUTED,
        true,
    );
    u.text(
        34.0,
        185.0,
        if idle { "—" } else { &v.fps },
        52.0,
        t::ACCENT,
        true,
    );
    u.text(169.0, 187.0, "FPS", 12.0, t::MUTED, true);
    u.right(330.0, 184.0, &v.frame_time, 19.0, t::TEXT);
    u.text(
        36.0,
        216.0,
        if idle {
            "Waiting for the first native frame"
        } else {
            "Native frames · generation excluded"
        },
        11.0,
        t::MUTED,
        false,
    );
    if let Some(displayed) = &v.displayed {
        u.right(
            330.0,
            216.0,
            &format!("{displayed} shown"),
            11.0,
            t::SECONDARY,
        );
    }
    u.rect(20.0, 244.0, 328.0, 94.0, t::WELL);
    u.text(36.0, 263.0, "FRAME PACING", 10.0, t::MUTED, true);
    if v.graph.is_empty() {
        u.text(
            36.0,
            305.0,
            "Frame history will appear here",
            12.0,
            t::MUTED,
            false,
        );
    } else {
        for i in 0..3 {
            u.rule(36.0, 280.0 + i as f32 * 18.0, 296.0, t::BORDER);
        }
        let n = v.graph.len().min(160);
        let dx = 296.0 / n.max(1) as f32;
        for (i, (height, warn)) in v.graph.iter().skip(v.graph.len() - n).enumerate() {
            let x = 36.0 + i as f32 * dx;
            u.c.rect(
                x * scale,
                (324.0 - height.clamp(0.0, 1.0) * 45.0) * scale,
                (x + dx.max(1.0) - 0.5) * scale,
                324.0 * scale,
                if *warn { t::WARNING } else { t::SECONDARY },
                1.0,
                true,
            );
        }
    }
    for (i, m) in v.frame.iter().enumerate() {
        let x = 20.0 + (i % 2) as f32 * 170.0;
        let y = 350.0 + (i / 2) as f32 * 56.0;
        u.rect(x, y, 158.0, 46.0, t::SURFACE);
        u.text(
            x + 12.0,
            y + 12.0,
            &m.label.to_uppercase(),
            9.0,
            t::MUTED,
            false,
        );
        let value = u.fit(&m.value, 13.0, 136.0);
        u.text(
            x + 12.0,
            y + 33.0,
            &value,
            13.0,
            m.color.unwrap_or(t::TEXT),
            true,
        );
    }
    let right_h = bh as f32 - 162.0;
    u.rect(360.0, 112.0, 340.0, right_h, t::SURFACE);
    u.icon(5, 376.0, 129.0, 18.0, t::SECONDARY);
    u.text(406.0, 140.0, "02  /  MEMORY", 11.0, t::TEXT, true);
    let mut y = u.rows(&v.memory, 376.0, 174.0, 306.0);
    if !v.memory_parts.is_empty() {
        u.rect(376.0, y - 4.0, 306.0, 6.0, t::RAISED);
        let mut x = 376.0;
        for &(part, color) in &v.memory_parts {
            let end = (x + part * 306.0).min(682.0);
            u.c.rect(
                x * scale,
                (y - 4.0) * scale,
                end * scale,
                (y + 2.0) * scale,
                color,
                1.0,
                true,
            );
            x = end;
        }
        if let Some(mark) = v.budget_mark {
            u.rule(376.0 + mark * 305.0, y - 6.0, 1.0, t::TEXT);
        }
        y += 22.0;
    }
    for (name, value, part, color) in &v.pools {
        let label = u.fit(name, 11.0, 205.0);
        u.c.disc(380.0 * scale, y * scale, 2.5 * scale, *color);
        u.text(390.0, y, &label, 11.0, t::MUTED, false);
        u.right(682.0, y, value, 11.0, t::TEXT);
        u.c.rect(
            390.0 * scale,
            (y + 10.0) * scale,
            682.0 * scale,
            (y + 12.0) * scale,
            t::RAISED,
            1.0,
            true,
        );
        u.c.rect(
            390.0 * scale,
            (y + 10.0) * scale,
            (390.0 + 292.0 * part.clamp(0.0, 1.0)) * scale,
            (y + 12.0) * scale,
            *color,
            1.0,
            true,
        );
        y += 29.0;
    }
    if v.memory.is_empty() {
        u.text(
            376.0,
            y,
            "Memory telemetry not available yet",
            11.0,
            t::MUTED,
            false,
        );
        y += 26.0;
    }
    y += 16.0;
    u.rule(376.0, y - 8.0, 306.0, t::BORDER);
    u.icon(5, 376.0, y + 5.0, 18.0, t::ACCENT);
    u.text(
        406.0,
        y + 16.0,
        "03  /  SHADERS & PIPELINES",
        11.0,
        t::TEXT,
        true,
    );
    u.rows(&v.pipelines, 376.0, y + 48.0, 306.0);
    u.rule(24.0, bh as f32 - 40.0, 672.0, t::BORDER);
    let warning = v
        .frame
        .iter()
        .chain(&v.memory)
        .chain(&v.pipelines)
        .find(|m| m.color == Some(t::WARNING) || m.color == Some(t::ERROR));
    if let Some(m) = warning {
        u.icon(7, 24.0, bh as f32 - 29.0, 14.0, m.color.unwrap());
        u.text(
            46.0,
            bh as f32 - 20.0,
            &format!("{}  ·  {}", m.label, m.value),
            11.0,
            m.color.unwrap(),
            false,
        );
    } else {
        u.icon(6, 24.0, bh as f32 - 29.0, 14.0, t::SECONDARY);
        u.text(
            46.0,
            bh as f32 - 20.0,
            "LIVE DIAGNOSTICS  ·  Native sampler / read only",
            11.0,
            t::MUTED,
            false,
        );
    }
    Some((w, h, u.c.finish()))
}

#[derive(Clone)]
pub struct Compiler {
    pub state: String,
    pub completed: String,
    pub activity: String,
    pub runtime: String,
    pub progress: Option<f32>,
    pub failures: Option<String>,
}
pub fn compiler(v: &Compiler, scale: f32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    let height = if v.failures.is_some() { 172 } else { 146 };
    let (w, h) = (
        (600.0 * scale).round().max(1.0) as u32,
        (height as f32 * scale).round().max(1.0) as u32,
    );
    let mut u = Ui {
        c: Canvas::new(w, h, false)?,
        s: scale,
    };
    let color = if v.failures.is_some() {
        t::ERROR
    } else if v.state == "COMPLETE" {
        t::ACCENT
    } else {
        t::SECONDARY
    };
    u.c.rect(0.0, 0.0, w as f32, h as f32, t::BACKGROUND, 1.0, true);
    u.c.round_border(
        scale,
        scale,
        w as f32 - scale,
        h as f32 - scale,
        12.0 * scale,
        t::BORDER,
        1.0,
    );
    // This real painted accent is also the source of the GPU's moving progress glint.
    u.c.gradient(
        22.0 * scale,
        3.0 * scale,
        102.0 * scale,
        6.0 * scale,
        color,
        t::TEXT,
    );
    u.rect(18.0, 20.0, 40.0, 40.0, t::RAISED);
    u.icon(
        if v.failures.is_some() {
            7
        } else if v.state == "COMPLETE" {
            6
        } else {
            5
        },
        28.0,
        30.0,
        20.0,
        color,
    );
    u.text(
        72.0,
        27.0,
        "ARGENLARP  /  PIPELINE COMPILER",
        10.0,
        t::MUTED,
        true,
    );
    u.text(
        72.0,
        50.0,
        match v.state.as_str() {
            "COMPLETE" => "Ready to play",
            "FAILED" => "Compilation needs attention",
            "IDLE" => "Ready when you are",
            "STARTING" => "Preparing your session",
            _ => "Building your next frames",
        },
        20.0,
        t::TEXT,
        true,
    );
    u.badge(492.0, 26.0, &v.state, color);
    u.rect(22.0, 82.0, 556.0, 6.0, t::RAISED);
    if let Some(progress) = v.progress.filter(|_| v.state != "COMPLETE") {
        let width = 556.0 * progress.clamp(0.0, 1.0);
        if width > 0.0 {
            u.c.rect(
                22.0 * scale,
                82.0 * scale,
                (22.0 + width) * scale,
                88.0 * scale,
                color,
                1.0,
                true,
            );
        }
    }
    u.text(
        22.0,
        109.0,
        &format!("{} completed", v.completed),
        12.0,
        t::TEXT,
        true,
    );
    u.right(578.0, 109.0, &v.activity, 12.0, t::MUTED);
    u.text(
        22.0,
        132.0,
        if v.progress.is_some() {
            "Current queued batch"
        } else {
            "Discovering work · total unknown"
        },
        10.0,
        t::MUTED,
        false,
    );
    u.right(578.0, 132.0, &v.runtime, 10.0, t::MUTED);
    if let Some(failed) = &v.failures {
        u.text(
            22.0,
            158.0,
            &format!("{failed} failed attempts · inspect F9 / runtime logs"),
            11.0,
            t::ERROR,
            false,
        );
    }
    Some((w, h, u.c.finish()))
}
