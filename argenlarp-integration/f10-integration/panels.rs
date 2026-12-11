//! GDI text and shared card primitives for the existing D3D12 upload renderer.
//! Work stays on the existing HUD worker / pipeline progress producer.
mod appearance;
mod dashboard;
pub(super) mod motion;
pub(super) mod progress_motion;
pub(super) mod tokens;
use super::{Band, Look, Panel, Picture, row_height, size, tone, top};
use appearance::Canvas;
use std::{sync::Mutex, time::Instant};

#[derive(Default)]
struct Top {
    output: Option<super::CornerOutput>,
    panel: Option<Panel>,
    prepared: Option<super::Prepared>,
}
static TOP: Mutex<Top> = Mutex::new(Top {
    output: None,
    panel: None,
    prepared: None,
});
pub(super) fn prepare_top(panel: &Panel) {
    {
        let top = TOP.lock().unwrap_or_else(|e| e.into_inner());
        if top.panel.as_ref().map(compiler_state) != Some(compiler_state(panel)) {
            super::compilation::state_transition(compiler_state(panel));
        }
    }
    let output = {
        let top = TOP.lock().unwrap_or_else(|e| e.into_inner());
        if top.panel.as_ref() == Some(panel) && top.prepared.is_some() {
            return;
        }
        top.output
    };
    let Some(output) = output else {
        return;
    };
    let Some(prepared) = super::prepare_corner(panel, output) else {
        return;
    };
    let mut top = TOP.lock().unwrap_or_else(|e| e.into_inner());
    if top.output == Some(output) {
        top.panel = Some(panel.clone());
        top.prepared = Some(prepared);
    }
}
fn compiler_state(panel: &Panel) -> &str {
    panel
        .rows
        .iter()
        .find(|r| label(r) == "Compiler")
        .map(value)
        .unwrap_or("")
}
pub(super) fn top_drawn(output: super::CornerOutput) -> Option<super::Prepared> {
    let mut top = TOP.lock().unwrap_or_else(|e| e.into_inner());
    if top.output != Some(output) {
        top.output = Some(output);
        top.panel = None;
        top.prepared = None;
        return None;
    }
    top.prepared.clone()
}
pub(super) fn clear_top() {
    let mut top = TOP.lock().unwrap_or_else(|e| e.into_inner());
    *top = Top::default();
}

struct Slide {
    value: motion::Value,
    last: Option<Instant>,
    open: bool,
}
static SLIDES: [Mutex<Slide>; 3] = [const {
    Mutex::new(Slide {
        value: motion::Value::new(0.0),
        last: None,
        open: false,
    })
}; 3];
pub(super) fn slide(place: usize, open: Option<bool>) -> f32 {
    let mut s = SLIDES[place].lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let dt = s.last.map_or(0.0, |last| {
        now.saturating_duration_since(last).as_secs_f32()
    });
    s.last = Some(now);
    s.value.advance(dt);
    if let Some(open) = open {
        s.open = open;
        s.value.target(
            if open { 1.0 } else { 0.0 },
            if open {
                tokens::PANEL_ENTER_MS
            } else {
                tokens::PANEL_EXIT_MS
            },
            reduced(),
        );
    }
    let value = s.value.get();
    if s.open {
        value.max(f32::EPSILON)
    } else {
        value
    }
}
fn reduced() -> bool {
    static REDUCED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *REDUCED.get_or_init(motion::reduced)
}

pub(super) fn raster(panel: &Panel, look: Look) -> Option<Picture> {
    if let Some((width, height, pixels)) = branded(panel, look.scale) {
        return Some(Picture {
            width,
            height,
            pixels: pixels.into_iter().map(|[r, g, b, _]| [r, g, b]).collect(),
        });
    }
    let (w, h) = size(panel, &look);
    let (width, height) = (look.px(w).max(1), look.px(h).max(1));
    let mut c = Canvas::new(width, height, false)?;
    let s = look.scale;
    let rgb = |c: [u8; 3]| (c[0], c[1], c[2]);
    c.rect(
        0.0,
        0.0,
        width as f32,
        height as f32,
        tokens::BACKGROUND,
        1.0,
        true,
    );
    c.round_rect(
        s,
        s,
        width as f32 - s,
        height as f32 - s,
        tokens::RADIUS * s,
        tokens::SURFACE,
        1.0,
    );
    let left = look.margin as f32 * s;
    let right = width as f32 - left;
    let mut y = top(panel, &look) as f32;
    for row in &panel.rows {
        let rh = row_height(&row.band, &look) as f32;
        let y0 = y * s;
        let y1 = (y + rh) * s;
        match &row.band {
            Band::Title => {
                c.rect(left, y1 - 2.0 * s, right, y1 - s, tokens::BORDER, 1.0, true);
            }
            Band::Selected => c.round_rect(
                left - 4.0 * s,
                y0 + 2.0 * s,
                right + 4.0 * s,
                y1 - 2.0 * s,
                6.0 * s,
                tokens::RAISED,
                1.0,
            ),
            Band::Rule => c.rect(
                left,
                (y + rh / 2.0) * s,
                right,
                (y + rh / 2.0) * s + s,
                tokens::BORDER,
                1.0,
                true,
            ),
            Band::Bars(bars) => {
                let n = bars.len().min(120);
                let step = (right - left) / 120.0;
                for (i, &(v, t)) in bars.iter().skip(bars.len() - n).enumerate() {
                    let x = right - (n - i) as f32 * step;
                    c.rect(
                        x,
                        y1 - 2.0 * s - v as f32 / 255.0 * (rh - 4.0) * s,
                        x + (step - s).max(s),
                        y1 - 2.0 * s,
                        rgb(tone(t)),
                        1.0,
                        true,
                    );
                }
            }
            Band::Meter { parts, mark, thick } => {
                c.round_rect(
                    left,
                    y0 + s,
                    right,
                    y0 + (1.0 + *thick as f32) * s,
                    2.0 * s,
                    tokens::RAISED,
                    1.0,
                );
                let mut at = 0.0;
                for &(len, col) in parts {
                    let end = (at + len as f32 / u16::MAX as f32).min(1.0);
                    if end > at {
                        c.rect(
                            left + at * (right - left),
                            y0 + s,
                            left + end * (right - left),
                            y0 + (1.0 + *thick as f32) * s,
                            rgb(col),
                            1.0,
                            true,
                        );
                    }
                    at = end;
                }
                if let Some(mark) = mark {
                    let x = left + *mark as f32 / u16::MAX as f32 * (right - left);
                    c.rect(x, y0, x + s, y1, tokens::TEXT, 1.0, true);
                }
            }
            _ => {}
        }
        let head = row.band == Band::Head;
        for (n, span) in row.spans.iter().enumerate() {
            let px = if head && n == 0 {
                30.0
            } else if row.band == Band::Title {
                13.0
            } else {
                15.0
            };
            let font = (
                if head {
                    tokens::HEAD_FACE
                } else {
                    tokens::BODY_FACE
                },
                (px * s).round().max(8.0) as u32,
                if head || row.band == Band::Title {
                    600
                } else {
                    400
                },
            );
            let x = left + span.column as f32 * super::CELL_W as f32 * s;
            // Split label/value rows by actual font measurements, avoiding overlap.
            let last = n + 1 == row.spans.len();
            let right_aligned = last && n > 0;
            let room = if right_aligned {
                right - x + 32.0 * s
            } else {
                row.spans.get(n + 1).map_or(right - x, |next| {
                    next.column.saturating_sub(span.column) as f32 * super::CELL_W as f32 * s
                        - 8.0 * s
                })
            };
            let text = c.fitted(&span.text, font, room.max(8.0));
            let middle = (y0 + y1) / 2.0;
            let color = if row.band == Band::Title {
                tokens::MUTED
            } else {
                rgb(tone(span.tone))
            };
            if right_aligned {
                c.text_right(right, middle, &text, font, color)
            } else {
                c.text(x, middle, &text, font, color)
            }
        }
        y += rh;
    }
    let pixels = c
        .finish()
        .into_iter()
        .map(|[r, g, b, _]| [r, g, b])
        .collect();
    Some(Picture {
        width,
        height,
        pixels,
    })
}

fn label(row: &super::Row) -> &str {
    row.spans.first().map_or("", |s| s.text.as_str())
}
fn value(row: &super::Row) -> &str {
    row.spans
        .last()
        .filter(|_| row.spans.len() > 1)
        .map_or("—", |s| s.text.as_str())
}
fn diagnostics(panel: &Panel) -> dashboard::Diagnostics {
    let mut v = dashboard::Diagnostics {
        compact: !panel.rows.iter().any(|r| matches!(r.band, Band::Bars(_))),
        ..Default::default()
    };
    let mut section = 0;
    let mut pool: Option<usize> = None;
    for row in &panel.rows {
        match &row.band {
            Band::Head => {
                v.fps = label(row).into();
                v.frame_time = row
                    .spans
                    .last()
                    .filter(|s| s.text.contains("ms"))
                    .map_or("—".into(), |s| s.text.clone());
                v.displayed = row
                    .spans
                    .iter()
                    .find(|s| s.text.starts_with('('))
                    .map(|s| s.text.trim_matches(['(', ')']).to_owned());
            }
            Band::Title => {
                let text = label(row);
                if text.starts_with("MEMORY") {
                    section = 1;
                } else if text.starts_with("SHADERS") {
                    section = 2;
                }
            }
            Band::Bars(bars) => {
                v.graph = bars
                    .iter()
                    .map(|(h, t)| (*h as f32 / 255.0, matches!(t, super::Tone::Fixed)))
                    .collect();
            }
            Band::Meter { parts, mark, .. } => {
                if let Some(i) = pool.take() {
                    v.pools[i].2 = parts.first().map_or(0.0, |p| p.0 as f32 / u16::MAX as f32);
                } else if section == 1 && v.memory_parts.is_empty() {
                    v.memory_parts = parts
                        .iter()
                        .map(|&(n, c)| (n as f32 / u16::MAX as f32, (c[0], c[1], c[2])))
                        .collect();
                    v.budget_mark = mark.map(|n| n as f32 / u16::MAX as f32);
                }
            }
            Band::Plain | Band::Selected => {
                let name = label(row);
                if name == "F9" {
                    continue;
                }
                let text = value(row);
                let status = row.spans.last().map(|s| s.tone);
                let color = match status {
                    Some(super::Tone::Fixed) => Some(tokens::WARNING),
                    Some(super::Tone::Now) => Some(tokens::SUCCESS),
                    _ => None,
                };
                if section == 1 && !["RAM", "VRAM", "shared"].contains(&name) {
                    let rgb = match row.spans.first().map(|s| s.tone) {
                        Some(super::Tone::Rgb(c)) => (c[0], c[1], c[2]),
                        _ => tokens::MUTED,
                    };
                    v.pools.push((name.into(), text.into(), 0.0, rgb));
                    pool = Some(v.pools.len() - 1);
                } else {
                    let metric = dashboard::Metric {
                        label: name.into(),
                        value: text.into(),
                        color,
                    };
                    match section {
                        1 => v.memory.push(metric),
                        2 => v.pipelines.push(metric),
                        _ => v.frame.push(metric),
                    }
                }
            }
            _ => {}
        }
    }
    v
}
pub(super) fn dimensions(panel: &Panel) -> Option<(u32, u32)> {
    match panel.rows.first().map(label) {
        Some("ARGENLARP  /  RUNTIME") => Some(dashboard::diagnostic_size(&diagnostics(panel))),
        Some("ARGENLARP  /  PIPELINES") => Some((
            600,
            if panel.rows.iter().any(|r| label(r) == "Failed attempts") {
                172
            } else {
                146
            },
        )),
        _ => None,
    }
}
fn branded(panel: &Panel, scale: f32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    match panel.rows.first().map(label) {
        Some("ARGENLARP  /  RUNTIME") => dashboard::diagnostics(&diagnostics(panel), scale),
        Some("ARGENLARP  /  PIPELINES") => {
            let get = |name: &str| {
                panel
                    .rows
                    .iter()
                    .find(|r| label(r) == name)
                    .map(value)
                    .unwrap_or("—")
                    .to_owned()
            };
            let progress = if get("Scope") == "Current queued batch" {
                panel.rows.iter().find_map(|r| {
                    if let Band::Meter { parts, .. } = &r.band {
                        Some(parts.first().map_or(0.0, |p| p.0 as f32 / u16::MAX as f32))
                    } else {
                        None
                    }
                })
            } else {
                None
            };
            let v = dashboard::Compiler {
                state: get("Compiler"),
                completed: get("Completed"),
                activity: format!("{} pending / active", get("Pending / active")),
                runtime: get("Runtime"),
                progress,
                failures: panel
                    .rows
                    .iter()
                    .find(|r| label(r) == "Failed attempts")
                    .map(|r| value(r).into()),
            };
            dashboard::compiler(&v, scale)
        }
        _ => None,
    }
}
