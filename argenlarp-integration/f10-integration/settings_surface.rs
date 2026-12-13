//! Product F10 canvas. Geometry is shared with layout.rs and the cached compositor.
use super::*;
use super::super::layout;

pub(super) fn paint(v: &View, w: u32, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    if w < 64 || h < 36 {
        return None;
    }
    let mut c = Canvas::new(w, h, v.chinese)?;
    let transform = layout::Transform::new(w as i32, h as i32)?;
    let k = transform.scale;
    let g = Geo {
        k,
        ox: transform.ox,
        oy: transform.oy,
        text: v.text,
    };
    let body = (BODY_FACE, g.px(21.0), 400);
    let small = (BODY_FACE, g.px(17.0), 400);
    let strong = (HEAD_FACE, g.px(23.0), 600);
    let micro = (HEAD_FACE, g.px(15.0), 600);
    // The scene stays visible around a deliberately framed settings workspace.
    c.rect(0.0, 0.0, w as f32, h as f32, tokens::BACKGROUND, 0.68, true);
    c.round_rect(
        g.x(120.0),
        g.y(60.0),
        g.x(1800.0),
        g.y(1016.0),
        g.s(22.0),
        tokens::BACKGROUND,
        0.98,
    );
    c.round_border(
        g.x(120.0),
        g.y(60.0),
        g.x(1800.0),
        g.y(1016.0),
        g.s(22.0),
        tokens::BORDER,
        1.0,
    );
    c.gradient(
        g.x(152.0),
        g.y(62.0),
        g.x(520.0),
        g.y(65.0),
        tokens::ACCENT,
        tokens::BACKGROUND,
    );
    c.icon(0, g.x(154.0), g.y(97.0), g.s(32.0), tokens::ACCENT);
    c.text(
        g.x(201.0),
        g.y(114.0),
        "ARGENLARP",
        (HEAD_FACE, g.px(35.0), 600),
        tokens::TEXT,
    );
    c.text(
        g.x(202.0),
        g.y(144.0),
        "RUNTIME CENTER",
        micro,
        tokens::MUTED,
    );
    c.text(
        g.x(474.0),
        g.y(106.0),
        "MAKE IT YOURS",
        micro,
        tokens::SECONDARY,
    );
    let title = v.domains.get(v.domain).map_or("Settings", String::as_str);
    c.text(
        g.x(472.0),
        g.y(150.0),
        title,
        (HEAD_FACE, g.px(38.0), 600),
        tokens::TEXT,
    );
    let dirty = v.status.contains("UNSAVED");
    c.round_rect(
        g.x(1420.0),
        g.y(90.0),
        g.x(1764.0),
        g.y(139.0),
        g.s(11.0),
        tokens::SURFACE,
        1.0,
    );
    c.disc(
        g.x(1442.0),
        g.y(114.0),
        g.s(4.0),
        if dirty {
            tokens::WARNING
        } else {
            tokens::SECONDARY
        },
    );
    c.text(
        g.x(1458.0),
        g.y(116.0),
        &v.status,
        small,
        if dirty {
            tokens::WARNING
        } else {
            tokens::MUTED
        },
    );
    c.text_right(
        g.x(1760.0),
        g.y(165.0),
        "F10 / ESC   CLOSE",
        micro,
        tokens::MUTED,
    );
    c.rect(
        g.x(152.0),
        g.y(185.0),
        g.x(1768.0),
        g.y(186.0),
        tokens::BORDER,
        1.0,
        true,
    );

    // Persistent side navigation, with one independent page strip above the cards.
    c.text(g.x(160.0), g.y(222.0), "WORKSPACE", micro, tokens::FAINT);
    for (i, name) in v.domains.iter().enumerate() {
        let layout::Rect(_, y, _, bottom) = layout::domain(i);
        let active = i == v.domain;
        if active {
            c.round_rect(
                g.x(148.0),
                g.y(y),
                g.x(436.0),
                g.y(bottom),
                g.s(11.0),
                tokens::RAISED,
                1.0,
            );
            c.round_border(
                g.x(148.0),
                g.y(y),
                g.x(436.0),
                g.y(bottom),
                g.s(11.0),
                tokens::SECONDARY,
                0.38,
            );
        }
        c.icon(
            i,
            g.x(166.0),
            g.y(y + 18.0),
            g.s(22.0),
            if active {
                tokens::ACCENT
            } else {
                tokens::MUTED
            },
        );
        c.text(
            g.x(205.0),
            g.y(y + 29.0),
            name,
            body,
            if active { tokens::TEXT } else { tokens::MUTED },
        );
        if active {
            c.chevron(g.x(416.0), g.y(y + 28.0), g.s(12.0), true, tokens::ACCENT);
        }
    }
    c.round_rect(
        g.x(148.0),
        g.y(756.0),
        g.x(436.0),
        g.y(866.0),
        g.s(12.0),
        tokens::WELL,
        1.0,
    );
    c.icon(6, g.x(166.0), g.y(776.0), g.s(20.0), tokens::SECONDARY);
    c.text(g.x(201.0), g.y(789.0), "YOUR SESSION", micro, tokens::TEXT);
    c.text(
        g.x(166.0),
        g.y(821.0),
        "F9  Live diagnostics",
        small,
        tokens::MUTED,
    );
    c.text(
        g.x(166.0),
        g.y(846.0),
        "Home / End  Sections",
        small,
        tokens::FAINT,
    );
    c.round_rect(
        g.x(148.0),
        g.y(886.0),
        g.x(436.0),
        g.y(930.0),
        g.s(10.0),
        tokens::SURFACE,
        1.0,
    );
    let query = c.fitted(&v.query, small, g.s(246.0));
    c.text(g.x(166.0), g.y(910.0), &query, small, tokens::MUTED);
    let n = v.tabs.len().max(1);
    let tw = (layout::TAB_END - layout::TAB_X) / n as f32;
    for (i, name) in v.tabs.iter().enumerate() {
        let layout::Rect(x, top, right, bottom) = layout::tab(i, n);
        if i == v.tab {
            c.round_rect(
                g.x(x),
                g.y(top),
                g.x(right),
                g.y(bottom),
                g.s(9.0),
                tokens::RAISED,
                1.0,
            );
        }
        let label = c.fitted(name, small, g.s(tw - 24.0));
        c.text(
            g.x(x + 12.0),
            g.y(225.0),
            &label,
            small,
            if i == v.tab {
                tokens::ACCENT
            } else {
                tokens::MUTED
            },
        );
    }
    c.round_rect(
        g.x(472.0),
        g.y(258.0),
        g.x(1328.0),
        g.y(880.0),
        g.s(14.0),
        tokens::WELL,
        1.0,
    );
    c.round_rect(
        g.x(1350.0),
        g.y(258.0),
        g.x(1768.0),
        g.y(930.0),
        g.s(14.0),
        tokens::SURFACE,
        1.0,
    );

    let (positions, end, scroll) = line_positions(v);
    let mut count = 0;
    for (i, line) in v.lines.iter().enumerate() {
        let (a, b) = positions[i];
        let (a, b) = (a - scroll, b - scroll);
        if a < LIST_TOP - 0.5 || b > LIST_BOTTOM + 0.5 {
            continue;
        }
        match line {
            Line::Heading(label) => {
                c.text(g.x(496.0), g.y((a + b) * 0.5), label, micro, tokens::MUTED);
            }
            Line::Row {
                label,
                value,
                values: _,
                control,
                dim,
                pending,
            } => {
                count += 1;
                let picked = i == v.picked;
                c.round_rect(
                    g.x(482.0),
                    g.y(a + 4.0),
                    g.x(1318.0),
                    g.y(b - 4.0),
                    g.s(10.0),
                    if picked {
                        tokens::RAISED
                    } else {
                        tokens::SURFACE
                    },
                    1.0,
                );
                if picked {
                    c.round_border(
                        g.x(482.0),
                        g.y(a + 4.0),
                        g.x(1318.0),
                        g.y(b - 4.0),
                        g.s(10.0),
                        tokens::SECONDARY,
                        0.5,
                    );
                }
                if *pending {
                    c.disc(g.x(500.0), g.y(a + 28.0), g.s(3.0), tokens::WARNING);
                }
                let label = c.fitted(label, body, g.s(450.0));
                c.text(
                    g.x(514.0),
                    g.y(a + 28.0),
                    &label,
                    body,
                    if *dim { tokens::MUTED } else { tokens::TEXT },
                );
                c.text(
                    g.x(514.0),
                    g.y(a + 54.0),
                    if *pending {
                        "Pending change · Apply to save"
                    } else if *dim {
                        "Managed by your launch configuration"
                    } else if matches!(control, Control::Action) {
                        "Select to continue"
                    } else {
                        "Saved setting"
                    },
                    small,
                    if *pending {
                        tokens::WARNING
                    } else {
                        tokens::FAINT
                    },
                );
                let ink = if *dim {
                    tokens::MUTED
                } else {
                    tokens::SECONDARY
                };
                match control {
                    Control::Switch(on) => {
                        let track = if *on { tokens::ACCENT } else { tokens::BORDER };
                        c.capsule(g.x(1210.0), g.y(a + 20.0), g.s(72.0), g.s(34.0), track);
                        c.disc(
                            g.x(if *on { 1265.0 } else { 1227.0 }),
                            g.y(a + 37.0),
                            g.s(12.0),
                            if *on { tokens::INK } else { tokens::TEXT },
                        );
                        c.text_right(
                            g.x(1192.0),
                            g.y(a + 38.0),
                            if *on { "ON" } else { "OFF" },
                            small,
                            ink,
                        );
                    }
                    Control::Slider { position, steps } => {
                        let p = *position as f32 / steps.saturating_sub(1).max(1) as f32;
                        c.text_right(g.x(1280.0), g.y(a + 24.0), value, small, ink);
                        c.capsule(
                            g.x(1000.0),
                            g.y(a + 47.0),
                            g.s(280.0),
                            g.s(4.0),
                            tokens::BORDER,
                        );
                        if p > 0.0 {
                            c.rect(
                                g.x(1000.0),
                                g.y(a + 47.0),
                                g.x(1000.0 + 280.0 * p),
                                g.y(a + 51.0),
                                tokens::SECONDARY,
                                1.0,
                                true,
                            );
                        }
                        c.disc(
                            g.x(1000.0 + 280.0 * p),
                            g.y(a + 49.0),
                            g.s(7.0),
                            tokens::TEXT,
                        );
                    }
                    Control::Choice => {
                        c.round_rect(
                            g.x(1000.0),
                            g.y(a + 15.0),
                            g.x(1290.0),
                            g.y(a + 59.0),
                            g.s(8.0),
                            tokens::WELL,
                            1.0,
                        );
                        let label = c.fitted(value, small, g.s(236.0));
                        c.text(g.x(1016.0), g.y(a + 38.0), &label, small, ink);
                        c.line(
                            (g.x(1264.0), g.y(a + 34.0)),
                            (g.x(1270.0), g.y(a + 40.0)),
                            g.s(1.5),
                            ink,
                        );
                        c.line(
                            (g.x(1270.0), g.y(a + 40.0)),
                            (g.x(1276.0), g.y(a + 34.0)),
                            g.s(1.5),
                            ink,
                        );
                    }
                    Control::ReadOnly => {
                        let label = c.fitted(value, small, g.s(320.0));
                        c.text_right(g.x(1290.0), g.y(a + 38.0), &label, small, ink);
                    }
                    Control::Action => {
                        c.icon(6, g.x(1258.0), g.y(a + 25.0), g.s(20.0), tokens::SECONDARY);
                    }
                }
            }
        }
    }
    if v.lines.is_empty() {
        c.icon(6, g.x(854.0), g.y(464.0), g.s(42.0), tokens::SECONDARY);
        c.text(
            g.x(738.0),
            g.y(542.0),
            "Everything is ready",
            strong,
            tokens::TEXT,
        );
    }
    if end - LIST_TOP > LIST_BOTTOM - LIST_TOP {
        let full = end - LIST_TOP;
        let track = LIST_BOTTOM - LIST_TOP;
        let y = LIST_TOP + scroll / full * track;
        c.capsule(
            g.x(1320.0),
            g.y(y),
            g.s(3.0),
            g.s(track * track / full),
            tokens::MUTED,
        );
    }
    c.text(
        g.x(486.0),
        g.y(910.0),
        &format!(
            "{} settings   ·   ↑ / ↓ Move   ·   ← / → Adjust   ·   Q / E Pages",
            v.lines
                .iter()
                .filter(|l| matches!(l, Line::Row { .. }))
                .count()
        ),
        small,
        tokens::MUTED,
    );
    let _ = count;

    // Context is a compact inspector, with saved/running evidence kept beside the edit.
    c.text(
        g.x(1376.0),
        g.y(287.0),
        "SETTING DETAILS",
        micro,
        tokens::SECONDARY,
    );
    let title = c.fitted(&v.help_title, strong, g.s(362.0));
    c.text(g.x(1376.0), g.y(325.0), &title, strong, tokens::TEXT);
    let mut lines = Vec::new();
    for text in c.wrap(&v.help_text, body, g.s(360.0)) {
        lines.push((text, tokens::TEXT));
    }
    lines.push((String::new(), tokens::MUTED));
    for note in &v.notes {
        for line in c.wrap(note, small, g.s(360.0)) {
            lines.push((
                line,
                if note.contains("Fixed") || note.contains("Experimental") {
                    tokens::WARNING
                } else {
                    tokens::MUTED
                },
            ));
        }
    }
    let visible = 16;
    let offset = v.detail.min(lines.len().saturating_sub(visible));
    for (i, (line, color)) in lines.iter().skip(offset).take(visible).enumerate() {
        c.text(
            g.x(1376.0),
            g.y(372.0 + i as f32 * 30.0),
            line,
            body,
            *color,
        );
    }
    if lines.len() > visible {
        c.text(
            g.x(1376.0),
            g.y(900.0),
            "Ctrl + ↑ / ↓  More details",
            small,
            tokens::MUTED,
        );
    }
    if let Some(choice) = v.choosing {
        c.round_rect(
            g.x(1362.0),
            g.y(354.0),
            g.x(1756.0),
            g.y(864.0),
            g.s(12.0),
            tokens::RAISED,
            1.0,
        );
        c.round_border(
            g.x(1362.0),
            g.y(354.0),
            g.x(1756.0),
            g.y(864.0),
            g.s(12.0),
            tokens::SECONDARY,
            0.6,
        );
        c.text(
            g.x(1380.0),
            g.y(382.0),
            "SELECT A VALUE",
            micro,
            tokens::SECONDARY,
        );
        c.text_right(g.x(1734.0), g.y(382.0), "ESC  BACK", micro, tokens::MUTED);
        let offset = choice.saturating_sub(layout::CHOICE_VISIBLE - 1);
        for (n, (label, current)) in v.options.iter().enumerate().skip(offset).take(layout::CHOICE_VISIBLE) {
            let layout::Rect(left, y, right, bottom) = layout::choice(n - offset);
            if n == choice {
                c.round_rect(
                    g.x(left),
                    g.y(y),
                    g.x(right),
                    g.y(bottom),
                    g.s(7.0),
                    tokens::SECONDARY,
                    0.18,
                );
            }
            let text = c.fitted(label, body, g.s(310.0));
            c.text(
                g.x(1388.0),
                g.y(y + 21.0),
                &text,
                body,
                if n == choice {
                    tokens::TEXT
                } else {
                    tokens::MUTED
                },
            );
            if *current {
                c.icon(6, g.x(1716.0), g.y(y + 12.0), g.s(16.0), tokens::ACCENT);
            }
        }
    }
    c.rect(
        g.x(152.0),
        g.y(948.0),
        g.x(1768.0),
        g.y(949.0),
        tokens::BORDER,
        1.0,
        true,
    );
    let note = v
        .foot_note
        .as_deref()
        .unwrap_or("Valid changes autosave. Restart-required changes apply at the next launch.");
    let note = c.fitted(note, small, g.s(1400.0));
    c.text(
        g.x(154.0),
        g.y(979.0),
        &note,
        small,
        if dirty {
            tokens::WARNING
        } else {
            tokens::MUTED
        },
    );
    for (rect, label, primary) in [(layout::CLOSE, "Close  /  F10", false)] {
        let layout::Rect(x, y, right, bottom) = rect;
        let width = right - x;
        c.round_rect(
            g.x(x),
            g.y(y),
            g.x(right),
            g.y(bottom),
            g.s(9.0),
            if primary {
                tokens::ACCENT
            } else {
                tokens::RAISED
            },
            1.0,
        );
        let font = (HEAD_FACE, g.px(19.0), 600);
        let tw = c.width(label, font);
        c.text(
            g.x(x + width * 0.5) - tw * 0.5,
            g.y(984.0),
            label,
            font,
            if primary { tokens::INK } else { tokens::TEXT },
        );
    }
    if let Some((title, text)) = &v.modal {
        c.rect(0.0, 0.0, w as f32, h as f32, tokens::BACKGROUND, 0.85, true);
        c.round_rect(
            g.x(520.0),
            g.y(358.0),
            g.x(1400.0),
            g.y(700.0),
            g.s(20.0),
            tokens::SURFACE,
            1.0,
        );
        c.icon(7, g.x(558.0), g.y(397.0), g.s(30.0), tokens::WARNING);
        c.text(
            g.x(608.0),
            g.y(417.0),
            title,
            (HEAD_FACE, g.px(34.0), 600),
            tokens::TEXT,
        );
        for (i, line) in c.wrap(text, body, g.s(790.0)).iter().enumerate() {
            c.text(
                g.x(558.0),
                g.y(490.0 + i as f32 * 36.0),
                line,
                body,
                tokens::MUTED,
            );
        }
        c.text(
            g.x(558.0),
            g.y(651.0),
            "ENTER  Discard and close       ESC  Keep editing",
            body,
            tokens::WARNING,
        );
    }
    Some((w, h, c.finish()))
}
