//! Unified runtime shell, reusing the existing GDI painter and overlay slot.
//! The settings state and input capture remain owned by `super::menu`.
//!
//! Painted on the processor with GDI (Bahnschrift and Verdana) into a
//! picture the size of the output only when something changes, and blended
//! over the game by each pixel's alpha (`larp_gpu::overlay`): the
//! background 20% see-through, the text and the controls solid. The layout
//! is that of a 1920 x 1080 reference, scaled and kept in a 16:9 area in
//! the middle. If painting fails, the same navigation is drawn as a text panel.

use std::collections::HashMap;
use std::ffi::c_void;

mod worker;
pub(super) use worker::PaintWorker;

use larp_game::settings::{Page, When};

use crate::modules::gameinput::mouse;

use super::State;
use super::center::{Action, Domain};
use super::menu::{
    self, BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RESET, RESET_ALL, RIGHT, UP,
};
use super::{diagnostics, transaction};

/// Where the cursor is in the new look.
#[derive(Default)]
pub(super) struct Place {
    tab: usize,
    /// Per tab: the row picked (an index into the tab's rows).
    row: Vec<usize>,
    /// Asking whether to reset the tab's options to their defaults.
    ask_reset: bool,
    /// Choosing a value of the row from its list (Enter opened it): the
    /// value the cursor is on.
    pub(super) choosing: Option<usize>,
    /// The last input came from a pad: its buttons are shown at the foot.
    pub(super) pad: bool,
    detail: usize,
}

pub(super) fn scroll_detail(s: &mut State, down: bool) {
    s.menu.look.detail = if down {
        s.menu.look.detail.saturating_add(3).min(4096)
    } else {
        s.menu.look.detail.saturating_sub(3)
    };
}

/// A row of a tab: an option or a runtime-center action.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Item {
    Opt(usize),
    Console,
    See,
    /// The size of the new look's text.
    Text,
    Motion,
    /// NVIDIA's shader heap.
    Heap,
    /// One of `super::extra::STARTS`.
    Start(usize),
    /// Writes every F10 setting to a shareable `.ini` (`super::share`).
    Export,
    /// Reads such a file, chosen in a dialog, and applies it.
    Import,
    /// Starts the game again (two presses).
    Restart,
    /// Keyboard driving (takes effect after a restart).
    KeyboardDriving,
    Action(Action),
    Diagnostic(diagnostics::Page, usize),
}

struct Section {
    title: &'static str,
    items: Vec<Item>,
}

struct Tab {
    name: &'static str,
    sections: Vec<Section>,
}

/// The tested options' places: tab, then its sections and their keys.
const LAYOUT: &[(&str, &[(&str, &[&str])])] = &[
    (
        "look.tab.display",
        &[
            (
                "look.section.output",
                &[
                    "*console",
                    "+display_mode",
                    "resolution",
                    "frame_rate",
                    "sync_interval",
                ],
            ),
            ("look.section.image", &["gamma", "exposure"]),
            ("look.section.language", &["language"]),
            ("look.section.output", &["+stretch"]),
            (
                "look.section.menu",
                &["*see", "*text", "*export", "*import", "*restart"],
            ),
        ],
    ),
    (
        "look.tab.controls",
        &[
            (
                "look.section.mouse",
                &["+sensitivity", "+invert_y", "+wheel_invert"],
            ),
            (
                "look.section.camera",
                &["first_person", "+vehicle_auto_center"],
            ),
            ("look.section.vehicle", &["*keyboard_driving"]),
            (
                "look.section.pad",
                &[
                    "+controls",
                    "+prompts",
                    "+ds_triggers",
                    "+ds_trigger_strength",
                    "+ds_lightbar",
                    "+ds_haptics",
                    "+haptics_gain",
                ],
            ),
        ],
    ),
    (
        "look.tab.hud",
        &[
            ("look.section.indicators", &["+advisor"]),
            (
                "look.section.panels",
                &[
                    "+panel_shown",
                    "+perf_overlay",
                    "+panel_corner",
                    "+panel_scale",
                    "+panel_opacity",
                    "+panel_color",
                ],
            ),
            ("look.section.panel_small", &["+panel_small_detail"]),
        ],
    ),
    (
        "look.tab.memory",
        &[(
            "look.section.memory",
            &["+stream_budget", "+card_budget", "*heap", "nvapi_cvv"],
        )],
    ),
    (
        "look.tab.upscaling",
        &[
            (
                "look.section.upscaler",
                &[
                    "upscaler",
                    "scaling_mode",
                    "upscaler_mode",
                    "upscaler_sharpening",
                ],
            ),
            ("look.section.detail", &["taa", "+graphics_preset"]),
        ],
    ),
    (
        "look.tab.frames",
        &[
            (
                "look.section.generation",
                &["frame_generation", "frame_generator", "+fg_backend"],
            ),
            ("look.section.compat", &["+mfg_unlocker"]),
            ("look.section.latency", &["reflex"]),
            (
                "look.section.blur",
                &["motion_blur", "motion_blur_limit", "motion_blur_scale"],
            ),
        ],
    ),
];

fn world_setting(key: &str) -> bool {
    larp_game::settings::is_world_setting(key)
}

/// The untested options' tabs, by their keys.
const UNTESTED_TABS: [&str; 4] = [
    "look.tab.quality",
    "look.tab.shadows",
    "look.tab.textures",
    "look.tab.water",
];

fn untested_tab(key: &str) -> usize {
    if key.contains("shadow") || key.starts_with("rt_") {
        1
    } else if key.starts_with("water") || key.starts_with("volumetrics") {
        3
    } else if key.starts_with("tex_")
        || key.contains("lod")
        || key.contains("texture")
        || key.contains("mip")
        || key.contains("cull")
        || key.contains("decoration")
        || key == "object_detail_distance"
    {
        2
    } else {
        0
    }
}

/// The tabs with the options there are, every option in one of them.
fn base_tabs(s: &State) -> Vec<Tab> {
    let find = |key: &str| s.opts.iter().position(|o| o.def.key == key);
    let mut placed = vec![false; s.opts.len()];
    let mut tabs: Vec<Tab> = LAYOUT
        .iter()
        .map(|(name, sections)| Tab {
            name,
            sections: sections
                .iter()
                .map(|(title, keys)| Section {
                    title,
                    items: keys
                        .iter()
                        .filter_map(|&k| {
                            if k == "*see" {
                                return Some(Item::See);
                            }
                            if k == "*text" {
                                return Some(Item::Text);
                            }
                            if k == "*heap" {
                                return Some(Item::Heap);
                            }
                            if k == "*restart" {
                                return Some(Item::Restart);
                            }
                            if k == "*export" {
                                return Some(Item::Export);
                            }
                            if k == "*import" {
                                return Some(Item::Import);
                            }
                            if k == "*keyboard_driving" {
                                return Some(Item::KeyboardDriving);
                            }
                            if let Some(key) = k.strip_prefix('+') {
                                return super::extra::start(key).map(Item::Start);
                            }
                            if k == "*console" {
                                return Some(Item::Console);
                            }
                            let o = find(k).filter(|&o| s.opts[o].def.page == Page::Picture)?;
                            placed[o] = true;
                            Some(Item::Opt(o))
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    // Tested options this layout does not name: under "Other" in the first tab.
    let other: Vec<Item> = (0..s.opts.len())
        .filter(|&o| {
            !placed[o]
                && s.opts[o].def.page == Page::Picture
                && !world_setting(s.opts[o].def.key)
                && !matches!(
                    s.opts[o].def.target,
                    larp_game::settings::Target::CrowdDensity
                        | larp_game::settings::Target::TrafficDensity
                )
        })
        .map(Item::Opt)
        .collect();
    tabs[0].sections.push(Section {
        title: "look.section.other",
        items: other,
    });
    let mut untested: Vec<Vec<Item>> = vec![Vec::new(); UNTESTED_TABS.len()];
    for (o, opt) in s.opts.iter().enumerate() {
        if opt.def.page == Page::Untested && !world_setting(opt.def.key) {
            untested[untested_tab(opt.def.key)].push(Item::Opt(o));
        }
    }
    for (name, items) in UNTESTED_TABS.iter().zip(untested) {
        tabs.push(Tab {
            name,
            sections: vec![Section {
                title: "look.section.untested",
                items,
            }],
        });
    }
    for t in &mut tabs {
        t.sections.retain(|s| !s.items.is_empty());
    }
    tabs.retain(|t| !t.sections.is_empty());
    tabs
}

fn tab(name: &'static str, title: &'static str, items: Vec<Item>) -> Tab {
    Tab {
        name,
        sections: vec![Section { title, items }],
    }
}

fn world_tab(s: &State) -> Tab {
    let find = |keys: &[&str]| {
        keys.iter()
            .filter_map(move |key| {
                s.opts
                    .iter()
                    .position(|opt| opt.def.key == *key)
                    .map(Item::Opt)
            })
            .collect::<Vec<_>>()
    };
    let sections = vec![
        Section {
            title: "PENDING WORLD SETTINGS",
            items: vec![
                Item::Action(Action::Apply),
                Item::Action(Action::Cancel),
                Item::Action(Action::Reload),
                Item::Action(Action::Defaults),
            ],
        },
        Section {
            title: "AMBIENT POPULATION · EXISTING ACTORS RETIRE NORMALLY",
            items: find(&["crowd_density", "traffic_density"]),
        },
        Section {
            title: "WORLD DISTANCE, OBJECTS & LOD · TITLE FIELDS, EFFECT UNVERIFIED",
            items: s
                .opts
                .iter()
                .enumerate()
                .filter(|(_, opt)| {
                    world_setting(opt.def.key)
                        && opt.def.category() == larp_game::settings::Category::World
                })
                .map(|(i, _)| Item::Opt(i))
                .collect(),
        },
    ];
    Tab {
        name: "World & Geometry",
        sections,
    }
}

fn tabs(s: &State) -> Vec<Tab> {
    let mut base = base_tabs(s);
    let mut result = match s.menu.center.domain {
        Domain::Home => vec![tab(
            "Overview",
            "CURRENT SESSION",
            vec![
                Item::Action(Action::Graphics),
                Item::Action(Action::Developer),
                Item::Action(Action::Controls),
            ],
        )],
        Domain::Graphics => {
            let mut out = Vec::new();
            for i in [0, 4, 5, 3] {
                let mut t = Tab {
                    name: base[i].name,
                    sections: std::mem::take(&mut base[i].sections),
                };
                for section in &mut t.sections {
                    section.items.retain(|item| match item {
                        Item::Opt(i) => transaction::graphics(s.opts[*i].def)
                            && !matches!(s.opts[*i].def.key, "scaling_mode" | "taa"),
                        Item::See | Item::Text | Item::Export | Item::Import | Item::Restart => {
                            false
                        }
                        Item::Start(i) => super::extra::STARTS[*i].key != "graphics_preset",
                        _ => true,
                    });
                }
                t.sections.retain(|sec| !sec.items.is_empty());
                t.sections.insert(
                    0,
                    Section {
                        title: "PENDING GRAPHICS",
                        items: vec![Item::Action(Action::Apply), Item::Action(Action::Cancel)],
                    },
                );
                out.push(t);
            }
            let rendering = s.opts.iter().enumerate()
                .filter(|(_, o)| matches!(o.def.key, "scaling_mode" | "taa"))
                .map(|(i, _)| Item::Opt(i)).collect();
            out.push(tab("Rendering", "RECONSTRUCTION & ANTI-ALIASING", rendering));
            let quality = base.iter().skip(6).flat_map(rows)
                .filter(|item| matches!(item, Item::Opt(i) if s.opts[*i].def.unavailable_reason().is_none()))
                .collect();
            out.push(tab("Graphics", "TITLE GRAPHICS · SCENE VALIDATION REQUIRED", quality));
            out.push(world_tab(s));
            let textures = s.opts.iter().enumerate()
                .filter(|(_, o)| world_setting(o.def.key) && o.def.category() == larp_game::settings::Category::Textures)
                .map(|(i, _)| Item::Opt(i)).collect();
            out.push(tab("Textures & Streaming", "TEXTURE DETAIL & STREAMING", textures));
            for t in &mut out {
                if !rows(t).contains(&Item::Action(Action::Apply)) {
                    t.sections.insert(0, Section { title: "PENDING GRAPHICS", items: vec![Item::Action(Action::Apply), Item::Action(Action::Cancel)] });
                }
                let provider = if t.name == "look.tab.memory" { Some(diagnostics::Page::Memory) }
                    else if t.name == "Textures & Streaming" { Some(diagnostics::Page::Streaming) } else { None };
                if let Some(page) = provider {
                    t.sections.push(Section { title: "LIVE TELEMETRY", items: (0..s.menu.inspector.report.pages[page as usize].len()).map(|i| Item::Diagnostic(page, i)).collect() });
                }
            }
            out.push(tab(
                "Profiles",
                "GRAPHICS PROFILES",
                [
                    Action::ProfileSlot,
                    Action::LoadProfile,
                    Action::SaveProfile,
                    Action::Quality,
                    Action::Balanced,
                    Action::Performance,
                    Action::RestoreLegacyPerformance,
                    Action::Defaults,
                    Action::Apply,
                    Action::Cancel,
                    Action::Reload,
                ]
                .into_iter()
                .map(Item::Action)
                .collect(),
            ));
            out
        }
        Domain::Developer => {
            use diagnostics::Page as P;
            [
                ("Overview", P::Overview),
                ("Performance", P::Performance),
                ("Shaders", P::Shaders),
                ("Pipelines", P::Pipelines),
                ("Resources", P::Resources),
                ("Streaming", P::Streaming),
                ("Events", P::Events),
            ]
            .into_iter()
            .map(|(name, page)| {
                let mut items = vec![
                    Item::Action(Action::Refresh),
                    Item::Action(Action::ExportDiagnostics),
                ];
                items.extend(
                    (0..s.menu.inspector.report.pages[page as usize].len())
                        .map(|i| Item::Diagnostic(page, i)),
                );
                tab(name, name, items)
            })
            .collect()
        }
        Domain::Controls => {
            let mut t = Tab {
                name: base[1].name,
                sections: std::mem::take(&mut base[1].sections),
            };
            t.sections.insert(
                0,
                Section {
                    title: "KEYBOARD BINDINGS",
                    items: vec![Item::Action(Action::LegacyBindings)],
                },
            );
            vec![t]
        }
        Domain::Interface => {
            let mut out = vec![Tab {
                name: base[2].name,
                sections: std::mem::take(&mut base[2].sections),
            }];
            let mut items = vec![
                Item::See,
                Item::Text,
                Item::Motion,
                Item::Export,
                Item::Import,
                Item::Restart,
            ];
            items.extend(
                s.opts
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| {
                        matches!(
                            o.def.target,
                            larp_game::settings::Target::Language
                                | larp_game::settings::Target::HudPlacement
                                | larp_game::settings::Target::HudScale
                        )
                    })
                    .map(|(i, _)| Item::Opt(i)),
            );
            out.push(tab("Interface", "INTERFACE & LEGACY SETTINGS", items));
            out
        }
        Domain::Experimental => base
            .into_iter()
            .skip(6)
            .map(|mut t| {
                for section in &mut t.sections {
                    section.items.retain(|item| matches!(item, Item::Opt(i) if s.opts[*i].def.unavailable_reason().is_some()));
                }
                t.sections.insert(
                    0,
                    Section {
                        title: "UNVERIFIED TITLE FIELDS",
                        items: vec![Item::Action(Action::Apply), Item::Action(Action::Cancel)],
                    },
                );
                t
            })
            .collect(),
    };
    if s.menu.center.domain == Domain::Home {
        result[0].sections.push(Section {
            title: "ENGINE STATUS",
            items: (0..s.menu.inspector.report.pages[0].len())
                .map(|i| Item::Diagnostic(diagnostics::Page::Overview, i))
                .collect(),
        });
    }
    let query = s.menu.center.query.trim();
    if !query.is_empty() {
        for t in &mut result {
            for section in &mut t.sections {
                section.items.retain(|item| match *item {
                    Item::Action(action) => format!("{} {}", action.label(), action.about())
                        .to_ascii_lowercase()
                        .contains(&query.to_ascii_lowercase()),
                    Item::Diagnostic(page, index) => s.menu.inspector.report.pages[page as usize]
                        .get(index)
                        .is_some_and(|r| diagnostics::matches(r, query)),
                    Item::Opt(i) => format!(
                        "{} {} {}",
                        s.opts[i].def.key,
                        menu::setting_label(s.opts[i].def),
                        menu::setting_about(s.opts[i].def)
                    )
                    .to_ascii_lowercase()
                    .contains(&query.to_ascii_lowercase()),
                    _ => true,
                });
            }
            t.sections.retain(|section| !section.items.is_empty());
        }
    }
    result
}

fn rows(tab: &Tab) -> Vec<Item> {
    tab.sections
        .iter()
        .flat_map(|s| s.items.iter().copied())
        .collect()
}

fn t(key: &str) -> &str {
    larp_core::i18n::text(key)
}

/// The new look's share of a press: `act`, the actions pressed or repeating.
/// How many values a row has and the index of the one it has, in the order
/// the help lists them; none for a row whose value is not chosen here.
fn values_of(s: &State, item: &Item) -> Option<(usize, usize)> {
    match *item {
        Item::Opt(o)
            if s.opts[o].env.is_none()
                && s.opts[o].def.unavailable_reason().is_none()
                && !(s.opts[o].def.target == larp_game::settings::Target::FirstPerson
                    && !crate::firstperson::available()) =>
        {
            Some((
                s.opts[o].def.choices.len() + 1,
                menu::index(transaction::selected(s, o)),
            ))
        }
        Item::Text => Some((
            TEXTS.len(),
            TEXTS
                .iter()
                .position(|t| t.0 == text_size(s).0)
                .unwrap_or(0),
        )),
        Item::Motion => Some((MOTIONS.len(), motion_preference(s))),
        Item::Heap => {
            let now = super::extra::asked().or(super::extra::heap().flatten());
            Some((
                super::extra::HEAPS.len(),
                super::extra::HEAPS
                    .iter()
                    .position(|&mb| Some(mb) == now)
                    .unwrap_or(0),
            ))
        }
        Item::Start(i)
            if !super::extra::fixed(i) && super::extra::STARTS[i].key == "display_mode" =>
        {
            larp_gpu::borderless_state().map(|borderless| (2, usize::from(borderless)))
        }
        Item::Start(i) if !super::extra::fixed(i) => Some((
            super::extra::STARTS[i].values.len(),
            super::extra::current(s, i),
        )),
        Item::See => Some((
            menu::SEES.len(),
            menu::SEES
                .iter()
                .position(|&v| v == menu::see(s))
                .unwrap_or(0),
        )),
        Item::Console if !menu::console_fixed() => Some((2, usize::from(menu::series_s(s)))),
        Item::KeyboardDriving => Some((2, usize::from(mouse::keyboard_driving_wanted()))),
        Item::Action(Action::ProfileSlot) => {
            Some((transaction::PROFILE_NAMES.len(), s.menu.editor.slot))
        }
        _ => None,
    }
}

/// The row given its value `to`, an index as [`values_of`] counts.
fn set_to(s: &mut State, item: Item, to: usize) {
    match item {
        Item::Opt(o) => {
            if menu::index(transaction::selected(s, o)) != to {
                transaction::stage(s, o, menu::pick(to));
            }
        }
        Item::Text => menu::set_value(s, "text", (to != 0).then_some(TEXTS[to].0)),
        Item::Motion => menu::set_value(s, "motion", (to != 0).then_some(MOTIONS[to])),
        Item::Heap => {
            let mb = super::extra::HEAPS[to];
            let now = super::extra::asked().or(super::extra::heap().flatten());
            if Some(mb) != now && !super::extra::set_heap(mb) {
                s.menu.note = Some(t("look.heap.refused").to_owned());
            }
        }
        Item::Start(i) => {
            if super::extra::STARTS[i].key == "display_mode" {
                super::display::start(s, to != 0);
            } else if super::extra::current(s, i) != to {
                super::extra::set(s, i, to);
            }
        }
        Item::See => menu::set_see(s, menu::SEES[to]),
        Item::Console => {
            if (to == 1) != menu::series_s(s) {
                menu::switch_console(s);
            }
        }
        Item::KeyboardDriving => menu::set_keyboard_driving(s, to != 0),
        Item::Action(Action::ProfileSlot) => {
            s.menu.editor.slot = to.min(transaction::PROFILE_NAMES.len() - 1)
        }
        Item::Action(_) | Item::Diagnostic(_, _) => {}
        Item::Restart | Item::Export | Item::Import => {}
    }
}

/// The new look's share of a press: `act`, the actions pressed or repeating.
pub(super) fn reset_input(s: &mut State, act: u32) -> bool {
    if !s.menu.look.ask_reset {
        return false;
    }
    if act & CONFIRM != 0 {
        let tabs = tabs(s);
        if let Some(tab) = tabs.get(s.menu.look.tab) {
            let picks: Vec<_> = rows(tab)
                .into_iter()
                .filter_map(|item| {
                    if let Item::Opt(o) = item
                        && s.opts[o].env.is_none()
                        && s.opts[o].def.unavailable_reason().is_none()
                        && transaction::graphics(s.opts[o].def)
                    {
                        Some((o, None))
                    } else {
                        None
                    }
                })
                .collect();
            if !picks.is_empty() {
                transaction::stage_batch(s, &picks);
            } else {
                for item in rows(tab) {
                    if let Item::Opt(o) = item
                        && s.opts[o].env.is_none()
                    {
                        transaction::stage(s, o, None);
                    }
                }
            }
        }
        s.menu.look.ask_reset = false;
    } else if act & (BACK | menu::TOGGLE) != 0 {
        s.menu.look.ask_reset = false;
    }
    true
}

/// Process one navigation action after the shell's modal/search handling.
pub(super) fn act_on(s: &mut State, act: u32) {
    if reset_input(s, act) {
        return;
    }
    if act & CONFIRM == 0 {
        s.menu.editor.confirm_save = false;
    }
    let tabs = tabs(s);
    let n = tabs.len();
    s.menu.look.row.resize(n, 0);
    s.menu.look.tab = s.menu.look.tab.min(n - 1);
    let tab = s.menu.look.tab;
    let list = rows(&tabs[tab]);
    let at = s.menu.look.row[tab].min(list.len().saturating_sub(1));
    if let Some(Item::Action(action)) = list.get(at)
        && act & CONFIRM != 0
        && *action != Action::ProfileSlot
    {
        super::center::action(s, *action);
        return;
    }
    s.menu.note = None;
    // Choosing from the row's list: up and down move, Enter takes, back leaves.
    if let Some(k) = s.menu.look.choosing {
        let Some((n, _)) = list.get(at).and_then(|i| values_of(s, i)) else {
            s.menu.look.choosing = None;
            return;
        };
        if act & UP != 0 {
            s.menu.look.choosing = Some((k + n - 1) % n);
        } else if act & DOWN != 0 {
            s.menu.look.choosing = Some((k + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.look.choosing = None;
            set_to(s, list[at], k);
        } else if act & BACK != 0 {
            s.menu.look.choosing = None;
        }
        return;
    }
    // Empty search results still allow page navigation and the normal discard guard.
    if act & PREV_PAGE != 0 {
        s.menu.look.tab = (tab + n - 1) % n;
        s.menu.look.detail = 0;
        return;
    }
    if act & NEXT_PAGE != 0 {
        s.menu.look.tab = (tab + 1) % n;
        s.menu.look.detail = 0;
        return;
    }
    if list.is_empty() {
        if act & BACK != 0 {
            menu::request_close(s);
        }
        return;
    }
    if act & UP != 0 {
        s.menu.look.row[tab] = (at + list.len() - 1) % list.len();
        s.menu.look.detail = 0;
    } else if act & DOWN != 0 {
        s.menu.look.row[tab] = (at + 1) % list.len();
        s.menu.look.detail = 0;
    } else if act & RESET_ALL != 0 {
        s.menu.look.ask_reset = true;
    } else if act & CONFIRM != 0
        && let Some((n, now)) = list.get(at).and_then(|i| values_of(s, i))
        && n > 2
    {
        s.menu.look.choosing = Some(now);
    } else if act & (LEFT | RIGHT | CONFIRM | RESET) != 0 {
        let back = act & LEFT != 0;
        match list.get(at) {
            Some(Item::Action(Action::ProfileSlot)) => {
                let n = transaction::PROFILE_NAMES.len();
                let current = s.menu.editor.slot;
                s.menu.editor.slot = if act & RESET != 0 {
                    0
                } else if back {
                    (current + n - 1) % n
                } else {
                    (current + 1) % n
                };
            }
            Some(Item::Action(action)) => {
                if act & CONFIRM != 0 {
                    super::center::action(s, *action);
                }
            }
            Some(Item::Diagnostic(_, _)) => {}
            Some(Item::Export) => {
                if act & CONFIRM != 0 {
                    s.menu.note = Some(super::share::export(s));
                }
            }
            Some(Item::Import) => {
                if act & CONFIRM != 0 {
                    s.menu.note = Some(super::share::start_import(s));
                }
            }
            Some(Item::Restart) => {
                if act & CONFIRM != 0 {
                    s.menu.note = Some("Apply pending edits, close the game normally, then press Play in ARGENLARP Launcher.".into());
                }
            }
            Some(Item::Text) => {
                let now = TEXTS
                    .iter()
                    .position(|t| t.0 == text_size(s).0)
                    .unwrap_or(0);
                let n = TEXTS.len();
                let to = if act & RESET != 0 {
                    0
                } else if back {
                    (now + n - 1) % n
                } else {
                    (now + 1) % n
                };
                menu::set_value(s, "text", (to != 0).then_some(TEXTS[to].0));
            }
            Some(Item::Motion) => {
                let now = motion_preference(s);
                let to = if act & RESET != 0 {
                    0
                } else if back {
                    (now + MOTIONS.len() - 1) % MOTIONS.len()
                } else {
                    (now + 1) % MOTIONS.len()
                };
                menu::set_value(s, "motion", (to != 0).then_some(MOTIONS[to]));
            }
            Some(Item::Heap) => {
                if act & RESET == 0 {
                    let now = super::extra::asked().or(super::extra::heap().flatten());
                    let to = match now {
                        Some(1024) if !back => 2048,
                        Some(2048) if back => 1024,
                        Some(mb @ (1024 | 2048)) => mb,
                        _ => {
                            if back {
                                2048
                            } else {
                                1024
                            }
                        }
                    };
                    if Some(to) != now && !super::extra::set_heap(to) {
                        s.menu.note = Some(t("look.heap.refused").to_owned());
                    }
                }
            }
            Some(&Item::Start(i)) if super::extra::STARTS[i].key == "graphics_preset" => {
                if act & CONFIRM != 0 {
                    super::extra::toggle_performance_preset(s);
                } else if act & RIGHT != 0 {
                    super::extra::apply_performance_preset(s);
                } else if act & (RESET | LEFT) != 0 {
                    super::extra::restore_performance_preset(s);
                }
            }
            Some(&Item::Start(i)) if super::extra::fixed(i) => {
                s.menu.note = Some(t("look.start.fixed").to_owned());
            }
            Some(&Item::Start(i)) => {
                let n = super::extra::STARTS[i].values.len();
                let now = super::extra::current(s, i);
                let to = if act & RESET != 0 {
                    0
                } else if back {
                    (now + n - 1) % n
                } else {
                    (now + 1) % n
                };
                if super::extra::STARTS[i].key == "display_mode" {
                    super::display::start(s, to != 0);
                } else {
                    super::extra::set(s, i, to);
                }
            }
            Some(Item::See) => {
                let now = menu::SEES
                    .iter()
                    .position(|&v| v == menu::see(s))
                    .unwrap_or(2);
                let count = menu::SEES.len();
                let to = if act & RESET != 0 {
                    menu::SEE_DEFAULT
                } else {
                    menu::SEES[if back {
                        (now + count - 1) % count
                    } else {
                        (now + 1) % count
                    }]
                };
                menu::set_see(s, to);
            }
            Some(Item::Console) if menu::console_fixed() => {
                s.menu.note = Some(t("look.console.cli").to_owned());
            }
            Some(Item::Console) => {
                if act & RESET == 0 || menu::series_s(s) {
                    menu::switch_console(s);
                }
            }
            Some(Item::KeyboardDriving) => {
                let now = usize::from(mouse::keyboard_driving_wanted());
                let to = if act & RESET != 0 { 0 } else { 1 - now };
                if to != now {
                    menu::set_keyboard_driving(s, to != 0);
                }
            }
            Some(&Item::Opt(o)) => match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
                Some(var) => {
                    s.menu.note = Some(larp_core::i18n::format("menu.note.fixed_by_env", &[&var]))
                }
                None if s.opts[o].def.unavailable_reason().is_some() => {
                    s.menu.note = s.opts[o].def.unavailable_reason().map(str::to_owned);
                }
                None if act & RESET != 0 => transaction::stage(s, o, None),
                None => {
                    let count = s.opts[o].def.choices.len() + 1;
                    let now = menu::index(transaction::selected(s, o));
                    let next = if back {
                        (now + count - 1) % count
                    } else {
                        (now + 1) % count
                    };
                    transaction::stage(s, o, menu::pick(next));
                }
            },
            None => {}
        }
    } else if act & BACK != 0 {
        menu::request_close(s);
    }
}

/// A row's control at the right of the list.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Control {
    /// Off or on, as a switch.
    Switch(bool),
    /// One of a list: the value, its place ("2 / 5") and both arrows.
    Choice,
    ReadOnly,
    Action,
}

/// A line of the list as it is laid out.
#[derive(Clone)]
enum Line {
    Heading(String),
    Row {
        label: String,
        value: String,
        values: Vec<String>,
        control: Control,
        dim: bool,
        pending: bool,
    },
}

/// What the picture shows, read from the state under its lock, so that the
/// painting (at the present) needs nothing of it.
#[derive(Clone)]
struct View {
    chinese: bool,
    title: String,
    tabs: Vec<String>,
    tab: usize,
    lines: Vec<Line>,
    picked: usize,
    help_title: String,
    help_text: String,
    options: Vec<(String, bool)>,
    /// The option the cursor is on while a value is chosen from the list.
    pub(super) choosing: Option<usize>,
    notes: Vec<String>,
    foot_note: Option<String>,
    pad: bool,
    ask_reset: bool,
    domains: Vec<String>,
    domain: usize,
    query: String,
    graph: Vec<f32>,
    modal: Option<(String, String)>,
    detail: usize,
    see: u8,
    /// The text's own scale (letters and button prompts, not the layout).
    text: f32,
    motion: larp_gpu::overlay::motion::Policy,
    status: String,
    words: Words,
}

/// The look's own words in the language shown.
#[derive(Clone)]
struct Words {
    options: String,
    buttons: [(String, char); 5],
    reset_title: String,
    reset_text: String,
    yes: String,
    no: String,
}

fn upper(text: &str, chinese: bool) -> String {
    if chinese {
        text.to_owned()
    } else {
        text.to_uppercase()
    }
}

/// The sizes of the new look's text: kept value, message key, scale (as Darner's).
const TEXTS: [(&str, &str, f32); 4] = [
    ("small", "look.text.small", 1.0),
    ("medium", "look.text.medium", 1.12),
    ("large", "look.text.large", 1.25),
    ("xlarge", "look.text.xlarge", 1.4),
];

const MOTIONS: [&str; 3] = ["system", "reduced", "off"];

fn motion_preference(s: &State) -> usize {
    let value = menu::value(s, "motion");
    MOTIONS
        .iter()
        .position(|v| Some(*v) == value.as_deref())
        .unwrap_or(0)
}

fn motion_policy(s: &State) -> larp_gpu::overlay::motion::Policy {
    use larp_gpu::overlay::motion::Policy;
    match motion_preference(s) {
        1 => Policy::Reduced,
        2 => Policy::Off,
        _ => {
            // SPI_GETCLIENTAREAANIMATION follows Windows Accessibility's
            // animation preference. Sample only when constructing a changed view.
            let mut enabled = 1i32;
            unsafe extern "system" {
                fn SystemParametersInfoW(
                    action: u32,
                    param: u32,
                    value: *mut c_void,
                    flags: u32,
                ) -> i32;
            }
            // SAFETY: a correctly sized BOOL output and a read-only SPI action.
            unsafe { SystemParametersInfoW(0x1042, 0, (&raw mut enabled).cast(), 0) };
            if enabled == 0 {
                Policy::Reduced
            } else {
                Policy::Full
            }
        }
    }
}

fn text_size(s: &State) -> (&'static str, &'static str, f32) {
    let kept = menu::value(s, "text");
    TEXTS
        .iter()
        .copied()
        .find(|t| Some(t.0) == kept.as_deref())
        .unwrap_or(TEXTS[0])
}

/// The text size kept in the menu's file, by its name (`small` when none).
pub(super) fn text_name(s: &State) -> &'static str {
    text_size(s).0
}

/// The names of the text sizes, the default first.
pub(super) fn text_names() -> Vec<&'static str> {
    TEXTS.iter().map(|t| t.0).collect()
}

pub(super) fn motion_name(s: &State) -> &'static str {
    MOTIONS[motion_preference(s)]
}

pub(super) fn motion_names() -> &'static [&'static str] {
    &MOTIONS
}

/// Only visible diagnostic pages keep the sampler and inspection worker alive.
pub(super) fn inspecting(s: &State) -> bool {
    inspection_pages(s) != 0
}

pub(super) fn inspection_pages(s: &State) -> u16 {
    use diagnostics::Page as P;
    if s.menu.bindings {
        return 0;
    }
    match s.menu.center.domain {
        Domain::Home => 1 << P::Overview as usize,
        Domain::Developer => 1 << s.menu.look.tab.min(6),
        Domain::Graphics if s.menu.look.tab == 3 => 1 << P::Memory as usize,
        Domain::Graphics if s.menu.look.tab == 7 => 1 << P::Streaming as usize,
        _ => 0,
    }
}

fn heap_name(mb: Option<u32>) -> String {
    match mb {
        Some(mb) => format!("{mb} MiB"),
        None => format!("512 MiB ({})", t("look.heap.driver_default")),
    }
}

fn console_name(series_s: bool) -> &'static str {
    if series_s {
        "Xbox Series S"
    } else {
        "Xbox Series X"
    }
}

fn view(s: &State) -> View {
    let chinese = larp_core::i18n::language().starts_with("zh");
    let tabs = tabs(s);
    let tab = s.menu.look.tab.min(tabs.len() - 1);
    let list = rows(&tabs[tab]);
    let at = s
        .menu
        .look
        .row
        .get(tab)
        .copied()
        .unwrap_or(0)
        .min(list.len().saturating_sub(1));
    let console_words = [
        console_name(false).to_owned(),
        console_name(true).to_owned(),
    ];
    let mut lines = Vec::new();
    let mut picked = 0;
    let mut n = 0;
    let mut pending_any = false;
    for section in &tabs[tab].sections {
        lines.push(Line::Heading(upper(t(section.title), chinese)));
        for item in &section.items {
            if n == at {
                picked = lines.len();
            }
            n += 1;
            lines.push(match *item {
                Item::Action(action) => Line::Row {
                    label: action.label().into(),
                    value: if action == Action::ProfileSlot {
                        transaction::PROFILE_NAMES[s.menu.editor.slot].into()
                    } else if action == Action::Apply {
                        format!("{} pending", transaction::count(s))
                    } else {
                        "Select".into()
                    },
                    values: if action == Action::ProfileSlot {
                        transaction::PROFILE_NAMES
                            .iter()
                            .map(|v| (*v).into())
                            .collect()
                    } else {
                        Vec::new()
                    },
                    control: if action == Action::ProfileSlot {
                        Control::Choice
                    } else {
                        Control::Action
                    },
                    dim: false,
                    pending: false,
                },
                Item::Diagnostic(page, index) => {
                    let r = s.menu.inspector.report.pages[page as usize].get(index);
                    Line::Row {
                        label: r.map_or_else(|| "Provider".into(), |r| r.label.clone()),
                        value: r.map_or_else(|| "Unavailable".into(), |r| r.value.clone()),
                        values: Vec::new(),
                        control: Control::ReadOnly,
                        dim: r.is_none(),
                        pending: false,
                    }
                }
                Item::Export => Line::Row {
                    label: t("look.share.export.label").to_owned(),
                    value: t("look.share.export.value").to_owned(),
                    values: vec![t("look.share.export.value").to_owned()],
                    control: Control::Choice,
                    dim: false,
                    pending: false,
                },
                Item::Import => Line::Row {
                    label: t("look.share.import.label").to_owned(),
                    value: t("look.share.import.value").to_owned(),
                    values: vec![t("look.share.import.value").to_owned()],
                    control: Control::Choice,
                    dim: false,
                    pending: false,
                },
                Item::Restart => Line::Row {
                    label: "Restart through Launcher".into(),
                    value: "Launcher required".into(),
                    values: Vec::new(),
                    control: Control::ReadOnly,
                    dim: true,
                    pending: false,
                },
                Item::KeyboardDriving => {
                    let on = mouse::keyboard_driving_wanted();
                    let pending = on != crate::vehicle::keyboard_driving();
                    pending_any |= pending;
                    Line::Row {
                        label: t("controls.keyboard_driving.label").to_owned(),
                        value: t(if on {
                            "menu.choice.on"
                        } else {
                            "menu.choice.off"
                        })
                        .to_owned(),
                        values: vec![
                            t("menu.choice.off").to_owned(),
                            t("menu.choice.on").to_owned(),
                        ],
                        control: Control::Switch(on),
                        dim: false,
                        pending,
                    }
                }
                Item::Text => Line::Row {
                    label: t("look.text.label").to_owned(),
                    value: t(text_size(s).1).to_owned(),
                    values: TEXTS.iter().map(|x| t(x.1).to_owned()).collect(),
                    control: Control::Choice,
                    dim: false,
                    pending: false,
                },
                Item::Motion => Line::Row {
                    label: "Menu motion".into(),
                    value: MOTIONS[motion_preference(s)].into(),
                    values: MOTIONS.iter().map(|v| (*v).into()).collect(),
                    control: Control::Choice,
                    dim: false,
                    pending: false,
                },
                Item::Heap => {
                    let read = super::extra::heap();
                    let pending = super::extra::asked().is_some_and(|a| Some(Some(a)) != read);
                    pending_any |= pending;
                    let shown = super::extra::asked().map(Some).or(read);
                    Line::Row {
                        label: t("look.heap.label").to_owned(),
                        value: shown.map_or_else(|| t("look.heap.unknown").to_owned(), heap_name),
                        values: super::extra::HEAPS
                            .iter()
                            .map(|&mb| heap_name(Some(mb)))
                            .collect(),
                        control: Control::Choice,
                        dim: read.is_none(),
                        pending,
                    }
                }
                Item::Start(i) => {
                    let o = &super::extra::STARTS[i];
                    let at = super::extra::current(s, i);
                    let fixed = super::extra::fixed(i);
                    if o.key == "display_mode" {
                        let status = super::display::status(s);
                        let actual = larp_gpu::borderless_state();
                        let (value, pending) = match status {
                            Some(super::display::Status::Applying) => {
                                ("Applying preview".to_owned(), true)
                            }
                            Some(super::display::Status::Confirm(until)) => (
                                format!(
                                    "Confirm · {}s",
                                    until
                                        .saturating_duration_since(std::time::Instant::now())
                                        .as_secs()
                                ),
                                true,
                            ),
                            Some(super::display::Status::Finished(_)) => ("Restoring".into(), true),
                            None => (
                                actual.map_or_else(
                                    || "Unavailable".into(),
                                    |v| {
                                        if v {
                                            "Borderless".into()
                                        } else {
                                            "Windowed".into()
                                        }
                                    },
                                ),
                                false,
                            ),
                        };
                        pending_any |= pending;
                        Line::Row {
                            label: "Window mode".into(),
                            value,
                            values: vec!["Windowed".into(), "Borderless".into()],
                            control: Control::Choice,
                            dim: fixed || actual.is_none(),
                            pending,
                        }
                    } else {
                        let values: Vec<String> = o
                            .values
                            .iter()
                            .map(|v| super::extra::name(v.1).to_owned())
                            .collect();
                        let off_on = o.values.len() == 2
                            && o.values.iter().all(|v| v.1.starts_with("menu.choice.o"));
                        Line::Row {
                            label: t(&format!("look.start.{}.label", o.key)).to_owned(),
                            value: values[at].clone(),
                            control: if off_on {
                                Control::Switch(o.values[at].0 == "1")
                            } else {
                                Control::Choice
                            },
                            values,
                            dim: fixed,
                            pending: false,
                        }
                    }
                }
                Item::See => Line::Row {
                    label: t("look.see.label").to_owned(),
                    value: format!("{} %", menu::see(s)),
                    values: menu::SEES.iter().map(|v| format!("{v} %")).collect(),
                    control: Control::Choice,
                    dim: false,
                    pending: false,
                },
                Item::Console => {
                    let chosen = menu::series_s(s);
                    let running = crate::console::current() == crate::console::Console::SeriesS;
                    let pending = !menu::console_fixed() && chosen != running;
                    pending_any |= pending;
                    Line::Row {
                        label: t("look.console.label").to_owned(),
                        value: console_words[usize::from(chosen)].clone(),
                        values: console_words.to_vec(),
                        control: Control::Choice,
                        dim: menu::console_fixed(),
                        pending,
                    }
                }
                Item::Opt(o) => {
                    let opt = &s.opts[o];
                    let selected = transaction::selected(s, o);
                    let label = menu::setting_label(opt.def).to_owned();
                    match &opt.env {
                        Some((text, _)) => Line::Row {
                            label,
                            value: text.clone(),
                            values: vec![text.clone()],
                            control: Control::Choice,
                            dim: true,
                            pending: false,
                        },
                        None => {
                            let values: Vec<String> = std::iter::once(opt.display_text(None))
                                .chain(
                                    (0..opt.def.choices.len()).map(|i| opt.display_text(Some(i))),
                                )
                                .collect();
                            let texts: Vec<&str> = opt.def.choices.iter().map(|c| c.text).collect();
                            let control = match selected {
                                Some(i) if texts == ["off", "on"] => Control::Switch(i == 1),
                                _ => Control::Choice,
                            };
                            let pending = selected != opt.wanted
                                || (opt.wanted != opt.running
                                    && matches!(opt.when(s.live), When::Start(_)));
                            pending_any |= pending;
                            let values: Vec<String> = values
                                .into_iter()
                                .enumerate()
                                .map(|(j, v)| with_size(s, opt, j.checked_sub(1), v))
                                .collect();
                            let value = with_size(s, opt, selected, opt.display_text(selected));
                            Line::Row {
                                label,
                                value,
                                values,
                                control,
                                dim: unused(s, opt)
                                    || opt.def.unavailable_reason().is_some()
                                    || transaction::supported(s, o, selected).is_err(),
                                pending,
                            }
                        }
                    }
                }
            });
        }
    }
    let (help_title, help_text, options, mut notes) = match list.get(at) {
        Some(Item::Action(action)) => (
            action.label().into(),
            action.about().into(),
            if *action == Action::ProfileSlot {
                transaction::PROFILE_NAMES
                    .iter()
                    .enumerate()
                    .map(|(i, name)| ((*name).into(), i == s.menu.editor.slot))
                    .collect()
            } else {
                Vec::new()
            },
            Vec::new(),
        ),
        Some(Item::Diagnostic(page, index)) => {
            match s.menu.inspector.report.pages[*page as usize].get(*index) {
                Some(r) => (
                    r.label.clone(),
                    r.detail.clone(),
                    Vec::new(),
                    vec![format!("\t{}", r.value)],
                ),
                None => (
                    "Provider".into(),
                    "No retained data is available.".into(),
                    Vec::new(),
                    Vec::new(),
                ),
            }
        }
        Some(Item::Export) => (
            t("look.share.export.label").to_owned(),
            larp_core::i18n::format("look.share.export.about", &[&super::share::FILE_NAME]),
            Vec::new(),
            vec![t("look.share.effect").to_owned()],
        ),
        Some(Item::Import) => (
            t("look.share.import.label").to_owned(),
            t("look.share.import.about").to_owned(),
            Vec::new(),
            vec![t("look.share.effect").to_owned()],
        ),
        Some(Item::Restart) => (
            "Restart through Launcher".into(),
            "Apply pending edits, close the game normally, then press Play in ARGENLARP Launcher. The launcher owns startup, launch overrides and process tracking.".into(),
            Vec::new(),
            Vec::new(),
        ),
        Some(Item::KeyboardDriving) => (
            t("controls.keyboard_driving.label").to_owned(),
            t("controls.about.keyboard_driving").to_owned(),
            vec![
                (
                    t("menu.choice.off").to_owned(),
                    !mouse::keyboard_driving_wanted(),
                ),
                (
                    t("menu.choice.on").to_owned(),
                    mouse::keyboard_driving_wanted(),
                ),
            ],
            Vec::new(),
        ),
        Some(Item::Text) => (
            t("look.text.label").to_owned(),
            t("look.text.about").to_owned(),
            TEXTS
                .iter()
                .map(|x| (t(x.1).to_owned(), x.0 == text_size(s).0))
                .collect(),
            Vec::new(),
        ),
        Some(Item::Motion) => (
            "Menu motion".into(),
            "System follows Windows animation effects. Reduced keeps short opacity feedback and removes movement, scale and light sweeps. Off presents changes immediately. This preference applies only to the F10 interface and is saved immediately.".into(),
            MOTIONS.iter().enumerate().map(|(i, value)| ((*value).into(), i == motion_preference(s))).collect(),
            Vec::new(),
        ),
        Some(Item::Heap) => {
            let read = super::extra::heap();
            let mut notes = vec![t("look.heap.admin").to_owned()];
            if read.is_none() {
                notes.push(t("look.heap.unknown").to_owned());
            }
            if let Some(a) = super::extra::asked() {
                notes.push(format!(
                    "\t{}",
                    larp_core::i18n::format("look.heap.asked", &[&heap_name(Some(a))])
                ));
            }
            (
                t("look.heap.label").to_owned(),
                t("look.heap.about").to_owned(),
                super::extra::HEAPS
                    .iter()
                    .map(|&mb| (heap_name(Some(mb)), read == Some(Some(mb))))
                    .collect(),
                notes,
            )
        }
        Some(&Item::Start(i)) => {
            let o = &super::extra::STARTS[i];
            let at = super::extra::current(s, i);
            let mut notes = if matches!(
                o.key,
                "display_mode"
                    | "graphics_preset"
                    | "ds_trigger_strength"
                    | "ds_lightbar"
                    | "haptics_gain"
            ) || o.key.starts_with("panel_")
                || (o.key == "ds_haptics" && crate::modules::gameinput::dualsense_haptics_live())
            {
                Vec::new()
            } else {
                vec![t("look.console.next").to_owned()]
            };
            if super::extra::fixed(i) {
                notes.push(larp_core::i18n::format(
                    "look.start.fixed_by",
                    &[&o.first.unwrap_or("")],
                ));
            }
            (
                t(&format!("look.start.{}.label", o.key)).to_owned(),
                t(&format!("look.start.{}.about", o.key)).to_owned(),
                o.values
                    .iter()
                    .enumerate()
                    .map(|(j, v)| (super::extra::name(v.1).to_owned(), j == at))
                    .collect(),
                notes,
            )
        }
        Some(Item::See) => (
            t("look.see.label").to_owned(),
            t("look.see.about").to_owned(),
            menu::SEES
                .iter()
                .map(|&v| (format!("{v} %"), v == menu::see(s)))
                .collect(),
            Vec::new(),
        ),
        Some(Item::Console) => {
            let chosen = menu::series_s(s);
            let running = crate::console::current() == crate::console::Console::SeriesS;
            let mut notes = vec![t("look.console.next").to_owned()];
            if menu::console_fixed() {
                notes.push(t("look.console.cli").to_owned());
            }
            notes.push(format!(
                "\t{}",
                larp_core::i18n::format("menu.status.this_run", &[&console_name(running)])
            ));
            (
                t("look.console.label").to_owned(),
                t("look.console.about").to_owned(),
                vec![
                    (console_words[0].clone(), !chosen),
                    (console_words[1].clone(), chosen),
                ],
                notes,
            )
        }
        Some(&Item::Opt(o)) => {
            let opt = &s.opts[o];
            // The default named for whose it is: the game's or the layer's.
            let layer = opt.def.target.layer_default().is_some();
            let short = larp_core::i18n::text(if layer {
                "menu.value.default"
            } else {
                "menu.value.title"
            });
            let shown = opt.display_text(None);
            let whose = t(if layer {
                "look.default.layer_name"
            } else {
                "look.default.title_name"
            });
            // "Default (Larp): DLSS ...", the value known after a colon.
            let detail = shown
                .strip_prefix(short)
                .map(str::trim)
                .and_then(|d| d.strip_prefix('('))
                .and_then(|d| d.strip_suffix(')'));
            let default_text = match detail {
                Some(d) if !d.is_empty() => format!("{whose}: {d}"),
                _ => whose.to_owned(),
            };
            let selected = transaction::selected(s, o);
            let mut options = vec![(with_size(s, opt, None, default_text), selected.is_none())];
            options.extend((0..opt.def.choices.len()).map(|i| {
                (
                    with_size(s, opt, Some(i), opt.display_text(Some(i))),
                    selected == Some(i),
                )
            }));
            let mut notes = Vec::new();
            let bounds = opt.def.bounds();
            notes.push(format!("Category: {:?}; hardware: {:?}; range {}–{}; step {}. Listed choices only.",
                opt.def.category(), opt.def.hardware(), bounds.minimum, bounds.maximum,
                bounds.step.map_or_else(|| "one listed choice (nonuniform)".into(), |v| v.to_string())));
            notes.push(format!("Persistence: {}", opt.def.persistence()));
            notes.push(format!("Performance: {}", opt.def.performance()));
            notes.push(format!("Visual quality: {}", opt.def.visual_quality()));
            if let Err(reason) = transaction::supported(s, o, selected) { notes.push(reason); }
            if transaction::graphics(opt.def) {
                notes.push(format!(
                    "Pending: {} / Saved request: {} / Running request: {}",
                    opt.display_text(transaction::selected(s, o)),
                    opt.display_text(opt.wanted),
                    opt.display_text(opt.running)
                ));
                notes.push("Changes are staged until Apply. Runtime provider status below is separate from the running request.".into());
                if opt.def.target.in_block() {
                    notes.push(format!("Engine apply observed: {}{}", opt.observed.map_or_else(|| "not observed".into(), |v| opt.number(v)),
                        if opt.queued.is_some() { " · awaiting settings-manager update" } else { "" }));
                }
            }
            if matches!(opt.def.key, "scaling_mode" | "upscaler_mode") {
                let (w, h) = output_size(s);
                notes.push(larp_core::i18n::format(
                    "look.res.output",
                    &[&format!("{w} × {h}")],
                ));
                if unused(s, opt) {
                    notes.push(
                        t(if opt.def.key == "scaling_mode" {
                            "look.res.unused_upscaler"
                        } else {
                            "look.res.needs_upscaler"
                        })
                        .to_owned(),
                    );
                }
            }
            match (&opt.env, opt.def.env) {
                (Some((text, _)), Some(var)) => {
                    notes.push(larp_core::i18n::format("menu.effect.env", &[&var, text]))
                }
                _ => {
                    let when = opt.when(s.live);
                    let soon = matches!(when, When::Now | When::Reset);
                    let running = if opt.wanted != opt.running && !soon {
                        larp_core::i18n::format(
                            "menu.status.this_run",
                            &[&opt.display_text(opt.running)],
                        )
                    } else {
                        super::ours_status(opt.def.target)
                    };
                    // A line after a tab: plain help under the pink note, in white.
                    notes.push(format!("{}\t{running}", super::file::when_localized(when)));
                }
            }
            if opt.env.is_none() {
                // What the first value, the default, is.
                let key = if opt.def.target.layer_default().is_some() {
                    "look.default.layer"
                } else {
                    "look.default.title"
                };
                notes.push(format!("	{}", t(key)));
            }
            if s.manager.is_none() && opt.def.target.in_block() {
                notes.push(t("menu.status.no_hooks").to_owned());
            }
            (
                menu::setting_label(opt.def).to_owned(),
                menu::setting_about(opt.def).to_owned(),
                options,
                notes,
            )
        }
        None => (
            "No matches".into(),
            "Change the search text, switch pages, or use Home/End to change sections.".into(),
            Vec::new(),
            Vec::new(),
        ),
    };
    if tabs[tab]
        .sections
        .iter()
        .any(|s| s.title == "look.section.untested")
    {
        notes.push(format!("\t{}", t("menu.page_about.untested")));
    }
    let foot_note = match &s.menu.note {
        Some(note) => Some(note.clone()),
        None if s.menu.inspector.error.is_some()
            && matches!(s.menu.center.domain, Domain::Home | Domain::Developer) =>
        {
            s.menu.inspector.error.clone()
        }
        None if transaction::count(s) > 0 => Some(format!(
            "{} unapplied graphics edits · Apply or Cancel in Graphics",
            transaction::count(s)
        )),
        None if pending_any => Some(
            "Saved request differs from this run; check the setting's application policy.".into(),
        ),
        None => None,
    };
    View {
        chinese,
        title: "ARGENLARP".to_owned(),
        tabs: tabs.iter().map(|t_| upper(t(t_.name), chinese)).collect(),
        tab,
        lines,
        picked,
        help_title: upper(&help_title, chinese),
        help_text,
        options,
        choosing: s.menu.look.choosing,
        notes,
        foot_note,
        pad: s.menu.look.pad,
        ask_reset: s.menu.look.ask_reset,
        domains: super::center::NAMES
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
        domain: s.menu.center.domain as usize,
        query: format!(
            "{}{}",
            if s.menu.center.searching {
                "Search: "
            } else {
                "/ Search · "
            },
            s.menu.center.query
        ),
        graph: if s.menu.center.domain == Domain::Developer && tab == 1 {
            s.menu.inspector.report.history.clone()
        } else {
            Vec::new()
        },
        modal: if s.menu.center.ask_discard {
            Some((
                "Discard pending graphics?".into(),
                "Enter / A discards edits and closes. Escape / B returns to editing.".into(),
            ))
        } else {
            match super::display::status(s) {
                Some(super::display::Status::Applying) => Some(("Applying window mode".into(), "Waiting for the presentation window. Escape / B restores the previous mode.".into())),
                Some(super::display::Status::Confirm(until)) => Some((format!("Keep this mode? {}s", until.saturating_duration_since(std::time::Instant::now()).as_secs()), "Enter / A confirms and saves. Escape / B or timeout restores the previous mode.".into())),
                _ => None,
            }
        },
        detail: s.menu.look.detail,
        see: menu::see(s),
        text: text_size(s).2,
        motion: motion_policy(s),
        status: format!(
            "{}  ·  {}",
            transaction::profile_name(s),
            if transaction::count(s) > 0 {
                format!("{} UNSAVED", transaction::count(s))
            } else {
                "SAVED".into()
            }
        ),
        words: Words {
            options: t("look.options").to_owned(),
            buttons: [
                (upper(t("look.foot.reset_all"), chinese), 'Y'),
                (upper(t("look.foot.reset_default"), chinese), 'X'),
                (upper(t("look.foot.switch_tab"), chinese), 'T'),
                (upper(t("look.foot.select"), chinese), 'A'),
                (upper(t("look.foot.back"), chinese), 'B'),
            ],
            reset_title: upper(t("look.reset.title"), chinese),
            reset_text: t("look.reset.text").to_owned(),
            yes: upper(t("look.reset.yes"), chinese),
            no: upper(t("look.reset.no"), chinese),
        },
    }
}

fn opt_of<'a>(s: &'a State, key: &str) -> Option<&'a super::Opt> {
    s.opts.iter().find(|o| o.def.key == key)
}

/// The value an option has in the file (the environment's first), if any.
fn value_of(opt: &super::Opt) -> Option<f64> {
    match &opt.env {
        Some((_, v)) => Some(*v),
        None => opt.wanted.map(|i| opt.def.choices[i].value),
    }
}

/// The output size chosen (at the next start), else the console's default.
fn output_size(s: &State) -> (u32, u32) {
    match opt_of(s, "resolution").and_then(value_of) {
        Some(v) => larp_game::settings::size_of(v),
        None if crate::console::current() == crate::console::Console::SeriesS => (1920, 1080),
        None => (3840, 2160),
    }
}

/// Whether DLSS or FSR upscales (the default is the layer's DLSS or FSR).
fn upscaler_on(s: &State) -> bool {
    opt_of(s, "upscaler")
        .and_then(value_of)
        .is_none_or(|v| v != 0.0)
}

/// Whether the option does nothing as the others stand.
fn unused(s: &State, opt: &super::Opt) -> bool {
    match opt.def.key {
        "first_person" => !crate::firstperson::available(),
        "scaling_mode" => upscaler_on(s),
        "upscaler_mode" => !upscaler_on(s),
        _ => false,
    }
}

/// The render size of a value of the render scale or of the upscaler's mode,
/// after its name: "2/3 · 1280 × 720".
fn with_size(s: &State, opt: &super::Opt, pick: Option<usize>, text: String) -> String {
    let (w, h) = output_size(s);
    let size = match opt.def.key {
        "scaling_mode" => {
            let i = match pick {
                Some(i) => Some(i),
                None => opt.title.map(|v| v as usize),
            };
            i.and_then(|i| opt.def.choices.get(i)).and_then(|c| {
                let (a, b) = c.text.split_once('/')?;
                let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
                Some((
                    (w as f64 * a / b).round() as u32,
                    (h as f64 * a / b).round() as u32,
                ))
            })
        }
        "upscaler_mode" => {
            let r = match &opt.env {
                Some((_, v)) => *v,
                None => pick.map_or(0.5, |i| opt.def.choices[i].value),
            };
            let side = |x: u32| (((x as f64 * r) / 16.0).round() as u32 * 16).max(16);
            Some((side(w), side(h)))
        }
        _ => None,
    };
    match size {
        Some((a, b)) => format!("{text} · {a} × {b}"),
        None => text,
    }
}

/// Shows the single ARGENLARP runtime center from the next present on.
/// The text fallback uses the same center state and input owner.
pub(super) fn show(s: &mut State) -> bool {
    if s.opts.is_empty() {
        return false;
    }
    let v = std::sync::Arc::new(view(s));
    // A first painting here, small, tells whether GDI paints at all.
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*AVAILABLE.get_or_init(|| Canvas::new(64, 36, false).is_some()) {
        fallback(&v);
        return true;
    }
    if s.menu.painter.is_none() {
        s.menu.painter = PaintWorker::start(v.clone());
        if s.menu.painter.is_some() {
            return true;
        }
    }
    if let Some(worker) = &s.menu.painter
        && worker.publish(v.clone())
    {
        return true;
    }
    fallback(&v);
    true
}

fn fallback(v: &View) {
    use larp_gpu::overlay::{Band, Panel, Row, Span, Tone};
    let line = |text: String, selected: bool| Row {
        band: if selected {
            Band::Selected
        } else {
            Band::Plain
        },
        spans: vec![Span {
            column: 1,
            text,
            tone: Tone::Text,
        }],
    };
    let top = v.picked.saturating_sub(5);
    let mut rows = vec![line(
        format!("ARGENLARP / {} / {}", v.domains[v.domain], v.tabs[v.tab]),
        false,
    )];
    rows.extend(
        v.lines
            .iter()
            .enumerate()
            .skip(top)
            .take(10)
            .map(|(i, row)| {
                line(
                    match row {
                        Line::Heading(title) => title.clone(),
                        Line::Row { label, value, .. } => format!("{label}: {value}"),
                    },
                    i == v.picked,
                )
            }),
    );
    rows.push(line(v.help_title.clone(), false));
    rows.extend(
        menu::wrap(&v.help_text, 72)
            .into_iter()
            .take(3)
            .map(|text| line(text, false)),
    );
    if let Some((title, detail)) = &v.modal {
        rows.push(line(title.clone(), true));
        rows.extend(
            menu::wrap(detail, 72)
                .into_iter()
                .take(2)
                .map(|text| line(text, false)),
        );
    }
    if let Some(note) = &v.foot_note {
        rows.push(line(note.clone(), false));
    }
    rows.push(line(
        "Home/End sections · Q/E pages · Enter select · Esc back".into(),
        false,
    ));
    larp_gpu::overlay::show(Panel { columns: 76, rows });
}

// ---------------------------------------------------------------- painting

type Rgb = (u8, u8, u8);

// ARGENLARP brand palette: obsidian background, lime action state, mint
// secondary state, warm off-white text, and blue-slate surfaces.
const PLUM_TL: Rgb = (0x0B, 0x10, 0x18);
const PLUM_BL: Rgb = (0x0B, 0x10, 0x18);
const PLUM_TR: Rgb = (0x15, 0x22, 0x2C);
const PLUM_BR: Rgb = (0x11, 0x19, 0x25);
const SURFACE: Rgb = (0x13, 0x1C, 0x27);
const WHITE: Rgb = (0xE8, 0xE9, 0xE3); // #E8E9E3
const IVORY: Rgb = (0xE8, 0xE9, 0xE3); // #E8E9E3
const LILAC: Rgb = (0x75, 0xD6, 0xC0); // #75D6C0
const INK: Rgb = (0x10, 0x18, 0x20); // #101820
const PINK: Rgb = (0xE5, 0xBD, 0x72);
const DIM: Rgb = (0x9A, 0xAA, 0xA8);

const TITLE_FACE: &str = "Bahnschrift SemiBold Condensed";
const HEAD_FACE: &str = "Bahnschrift SemiBold Condensed";
const BODY_FACE: &str = "Segoe UI";
const CHINESE_FACE: &str = "Microsoft YaHei UI";

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pels_per_meter: i32,
    y_pels_per_meter: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

#[repr(C)]
struct GdiSize {
    cx: i32,
    cy: i32,
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    fn DeleteDC(hdc: *mut c_void) -> i32;
    fn CreateDIBSection(
        hdc: *mut c_void,
        info: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: *mut c_void,
        offset: u32,
    ) -> *mut c_void;
    fn SelectObject(hdc: *mut c_void, object: *mut c_void) -> *mut c_void;
    fn DeleteObject(object: *mut c_void) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> *mut c_void;
    fn SetBkMode(hdc: *mut c_void, mode: i32) -> i32;
    fn SetTextColor(hdc: *mut c_void, color: u32) -> u32;
    fn TextOutW(hdc: *mut c_void, x: i32, y: i32, text: *const u16, count: i32) -> i32;
    fn GetTextExtentPoint32W(
        hdc: *mut c_void,
        text: *const u16,
        count: i32,
        size: *mut GdiSize,
    ) -> i32;
    fn GdiFlush() -> i32;
}

const TRANSPARENT: i32 = 1;
const ANTIALIASED_QUALITY: u32 = 4;
const DEFAULT_CHARSET: u32 = 1;

type Font = (&'static str, u32, i32);

/// A DIB section to paint on: shapes into its pixels, text with GDI as it
/// comes (GDI leaves the alpha byte of the pixels it touched at 0, which
/// [`Canvas::finish`] makes solid).
struct Canvas {
    dc: *mut c_void,
    bitmap: *mut c_void,
    old: *mut c_void,
    bits: *mut u8,
    w: i32,
    h: i32,
    fonts: HashMap<Font, *mut c_void>,
    chinese: bool,
}

impl Canvas {
    fn new(w: u32, h: u32, chinese: bool) -> Option<Canvas> {
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: size_of::<BitmapInfoHeader>() as u32,
                width: w as i32,
                height: -(h as i32),
                planes: 1,
                bit_count: 32,
                compression: 0,
                size_image: 0,
                x_pels_per_meter: 0,
                y_pels_per_meter: 0,
                clr_used: 0,
                clr_important: 0,
            },
            colors: [0],
        };
        // SAFETY: a DC and a DIB section of our own, released in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, std::ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT);
            Some(Canvas {
                dc,
                bitmap,
                old,
                bits: bits.cast(),
                w: w as i32,
                h: h as i32,
                fonts: HashMap::new(),
                chinese,
            })
        }
    }

    fn px(&mut self) -> &mut [u8] {
        // SAFETY: the DIB section's pixels, 4 bytes each, ours while the canvas lives; GDI's
        // drawing so far is finished first.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }

    fn font(&mut self, (face, px, weight): Font) -> *mut c_void {
        let face = if self.chinese { CHINESE_FACE } else { face };
        *self.fonts.entry((face, px, weight)).or_insert_with(|| {
            let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
            // SAFETY: a font of our own, deleted in `drop`.
            unsafe {
                CreateFontW(
                    -(px as i32),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    0,
                    0,
                    ANTIALIASED_QUALITY,
                    0,
                    name.as_ptr(),
                )
            }
        })
    }

    fn width(&mut self, text: &str, font: Font) -> f32 {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = GdiSize { cx: 0, cy: 0 };
        // SAFETY: our DC and font; the text and size are ours.
        unsafe {
            SelectObject(self.dc, f);
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut size);
        }
        size.cx as f32
    }

    /// Text at `x` with its middle at `mid`.
    fn text(&mut self, x: f32, mid: f32, text: &str, font: Font, (r, g, b): Rgb) {
        let f = self.font(font);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let top = mid - font.1 as f32 * if font.0 == BODY_FACE { 0.70 } else { 0.62 };
        // SAFETY: our DC and font; the text is ours.
        unsafe {
            SelectObject(self.dc, f);
            SetTextColor(
                self.dc,
                u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16,
            );
            TextOutW(
                self.dc,
                x.round() as i32,
                top.round() as i32,
                wide.as_ptr(),
                wide.len() as i32,
            );
        }
    }

    fn text_right(&mut self, right: f32, mid: f32, text: &str, font: Font, rgb: Rgb) {
        let w = self.width(text, font);
        self.text(right - w, mid, text, font, rgb);
    }

    /// React Bits GradientText: a restrained static palette across the brand.
    /// No perpetual shimmer, blur or additional raster pass.
    fn gradient_text(&mut self, x: f32, mid: f32, text: &str, font: Font, from: Rgb, to: Rgb) {
        let width = self.width(text, font).max(1.0);
        let mut offset = 0.0;
        for ch in text.chars() {
            let glyph = ch.to_string();
            self.text(
                x + offset,
                mid,
                &glyph,
                font,
                mix_rgb(from, to, offset / width),
            );
            offset += self.width(&glyph, font);
        }
    }

    /// `text` cut with "…" to fit `room`.
    fn fitted(&mut self, text: &str, font: Font, room: f32) -> String {
        if self.width(text, font) <= room {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        for n in (0..chars.len()).rev() {
            let cut = chars[..n].iter().collect::<String>().trim_end().to_owned() + "…";
            if self.width(&cut, font) <= room {
                return cut;
            }
        }
        String::new()
    }

    /// `text` broken into lines no wider than `room`.
    fn wrap(&mut self, text: &str, font: Font, room: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        let cjk = text.chars().any(|c| larp_core::i18n::char_width(c) > 1);
        let pieces: Vec<String> = if cjk {
            text.chars().map(String::from).collect()
        } else {
            text.split_whitespace()
                .flat_map(|word| {
                    if self.width(word, font) > room {
                        word.chars()
                            .map(String::from)
                            .chain(std::iter::once(" ".into()))
                            .collect::<Vec<_>>()
                    } else {
                        vec![format!("{word} ")]
                    }
                })
                .collect()
        };
        for p in pieces {
            let next = format!("{line}{p}");
            if !line.is_empty() && self.width(next.trim_end(), font) > room {
                lines.push(line.trim_end().to_owned());
                line = p;
            } else {
                line = next;
            }
        }
        if !line.trim().is_empty() {
            lines.push(line.trim_end().to_owned());
        }
        lines
    }

    /// `rgb` over pixel `(x, y)` by `a`; `solid`: the pixel becomes as solid as that much of it.
    fn put(px: &mut [u8], w: i32, h: i32, x: i32, y: i32, (r, g, b): Rgb, a: f32, solid: bool) {
        if x < 0 || y < 0 || x >= w || y >= h || a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let i = (y * w + x) as usize * 4;
        let p = &mut px[i..i + 4];
        p[0] = mix(p[0], b, a);
        p[1] = mix(p[1], g, a);
        p[2] = mix(p[2], r, a);
        if solid {
            let old = if p[3] == 0 { 255.0 } else { f32::from(p[3]) };
            p[3] = (old + (255.0 - old) * a).round().clamp(1.0, 255.0) as u8;
        }
    }

    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, rgb: Rgb, a: f32, solid: bool) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, rgb, a * cx * cy, solid);
            }
        }
    }

    fn gradient(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, left: Rgb, right: Rgb) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        let span = (x1 - x0).max(1.0);
        for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
            let t = ((x as f32 + 0.5 - x0) / span).clamp(0.0, 1.0);
            let cx = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
            let c = mix_rgb(left, right, t);
            for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
                let cy = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
                Self::put(px, w, h, x, y, c, cx * cy, true);
            }
        }
    }

    fn outline(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, rgb: Rgb, a: f32) {
        self.rect(x0, y0, x1, y0 + t, rgb, a, true);
        self.rect(x0, y1 - t, x1, y1, rgb, a, true);
        self.rect(x0, y0 + t, x0 + t, y1 - t, rgb, a, true);
        self.rect(x1 - t, y0 + t, x1, y1 - t, rgb, a, true);
    }

    /// A shape by its signed distance (negative inside) over its box, smoothed at the edge.
    fn shape(
        &mut self,
        (x0, y0, x1, y1): (f32, f32, f32, f32),
        rgb: Rgb,
        a: f32,
        solid: bool,
        d: impl Fn(f32, f32) -> f32,
    ) {
        let (w, h) = (self.w, self.h);
        let px = self.px();
        for y in (y0.floor() as i32 - 1).max(0)..(y1.ceil() as i32 + 1).min(h) {
            for x in (x0.floor() as i32 - 1).max(0)..(x1.ceil() as i32 + 1).min(w) {
                let cover = (0.5 - d(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if cover > 0.0 {
                    Self::put(px, w, h, x, y, rgb, a * cover, solid);
                }
            }
        }
    }

    fn capsule(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: Rgb) {
        let r = h / 2.0;
        let (ax, bx, cy) = (x + r, x + w - r, y + r);
        self.shape((x, y, x + w, y + h), rgb, 1.0, true, |px, py| {
            let qx = px.clamp(ax, bx);
            ((px - qx).powi(2) + (py - cy).powi(2)).sqrt() - r
        });
    }

    fn round_rect(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        radius: f32,
        rgb: Rgb,
        alpha: f32,
    ) {
        self.shape((x0, y0, x1, y1), rgb, alpha, true, |x, y| {
            let dx = x - x.clamp(x0 + radius, x1 - radius);
            let dy = y - y.clamp(y0 + radius, y1 - radius);
            (dx * dx + dy * dy).sqrt() - radius
        });
    }

    fn round_border(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        radius: f32,
        rgb: Rgb,
        alpha: f32,
    ) {
        self.shape((x0, y0, x1, y1), rgb, alpha, true, |x, y| {
            let dx = (x - (x0 + x1) * 0.5).abs() - ((x1 - x0) * 0.5 - radius);
            let dy = (y - (y0 + y1) * 0.5).abs() - ((y1 - y0) * 0.5 - radius);
            let distance =
                (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - radius;
            distance.abs() - 0.65
        });
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, rgb: Rgb) {
        self.shape(
            (cx - r, cy - r, cx + r, cy + r),
            rgb,
            1.0,
            true,
            |px, py| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r,
        );
    }

    fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, rgb: Rgb) {
        self.shape(
            (cx - r - t, cy - r - t, cx + r + t, cy + r + t),
            rgb,
            1.0,
            true,
            |px, py| (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r).abs() - t / 2.0,
        );
    }

    fn line(&mut self, (ax, ay): (f32, f32), (bx, by): (f32, f32), t: f32, rgb: Rgb) {
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let r = t / 2.0;
        let b = (
            ax.min(bx) - r,
            ay.min(by) - r,
            ax.max(bx) + r,
            ay.max(by) + r,
        );
        self.shape(b, rgb, 1.0, true, |px, py| {
            let s = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
            ((px - ax - s * dx).powi(2) + (py - ay - s * dy).powi(2)).sqrt() - r
        });
    }

    /// A chevron pointing left or right, its middle at `(x, y)`, `h` high.
    fn chevron(&mut self, x: f32, y: f32, h: f32, right: bool, rgb: Rgb) {
        let w = h * 0.45 * if right { 1.0 } else { -1.0 };
        let t = (h * 0.13).max(1.4);
        self.line((x - w / 2.0, y - h / 2.0), (x + w / 2.0, y), t, rgb);
        self.line((x + w / 2.0, y), (x - w / 2.0, y + h / 2.0), t, rgb);
    }

    /// The picture as RGBA: GDI's letters (alpha left at 0) made solid.
    fn finish(mut self) -> Vec<[u8; 4]> {
        self.px()
            .chunks_exact(4)
            .map(|p| [p[2], p[1], p[0], if p[3] == 0 { 255 } else { p[3] }])
            .collect()
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: objects created by `new` and `font`, deselected before deletion.
        unsafe {
            SelectObject(self.dc, self.old);
            for &f in self.fonts.values() {
                DeleteObject(f);
            }
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

fn mix(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
        .round()
        .clamp(0.0, 255.0) as u8
}

fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t))
}

const LIST_TOP: f32 = 171.0;
const LIST_BOTTOM: f32 = 850.0;

/// Shared by painting and GPU focus feedback, including scrolled rows.
fn line_positions(v: &View) -> (Vec<(f32, f32)>, f32, f32) {
    let mut y = LIST_TOP;
    let positions: Vec<_> = v
        .lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if matches!(line, Line::Heading(_)) && i > 0 {
                y += 22.0;
            }
            let start = y;
            y += if matches!(line, Line::Heading(_)) {
                52.0
            } else {
                68.0
            };
            (start, y)
        })
        .collect();
    let mut scroll = 0.0;
    if let Some(&(_, end)) = positions.get(v.picked) {
        let first = if v.picked > 0 && matches!(v.lines[v.picked - 1], Line::Heading(_)) {
            v.picked - 1
        } else {
            v.picked
        };
        scroll = (end - LIST_BOTTOM).max(0.0);
        if positions[first].0 - scroll < LIST_TOP {
            scroll = positions[first].0 - LIST_TOP;
        }
    }
    (positions, y, scroll.clamp(0.0, (y - LIST_BOTTOM).max(0.0)))
}

fn motion_target(v: &View) -> larp_gpu::overlay::motion::Target {
    use std::hash::{Hash, Hasher};
    let (positions, _, scroll) = line_positions(v);
    let focus = positions
        .get(v.picked)
        .filter(|_| !v.ask_reset && v.modal.is_none())
        .map_or([0.0; 4], |&(top, bottom)| {
            [33.0, top - scroll + 2.0, 937.0, bottom - top - 4.0]
        });
    let mut interaction = std::collections::hash_map::DefaultHasher::new();
    v.picked.hash(&mut interaction);
    if let Some(Line::Row { value, .. }) = v.lines.get(v.picked) {
        value.hash(&mut interaction);
    }
    v.choosing.hash(&mut interaction);
    larp_gpu::overlay::motion::Target {
        page: (v.domain << 16)
            | (v.tab << 2)
            | usize::from(v.modal.is_some())
            | (usize::from(v.ask_reset) << 1),
        selection: interaction.finish() as usize,
        focus,
        policy: v.motion,
    }
}

/// The reference's measures scaled into the picture: `k` reference pixels to one, and the
/// 16:9 area's corner.
#[derive(Clone, Copy)]
struct Geo {
    k: f32,
    ox: f32,
    oy: f32,
    /// The text's own scale ([`TEXTS`]).
    text: f32,
}

impl Geo {
    fn x(&self, v: f32) -> f32 {
        self.ox + v * self.k
    }
    fn y(&self, v: f32) -> f32 {
        self.oy + v * self.k
    }
    fn s(&self, v: f32) -> f32 {
        v * self.k
    }
    fn px(&self, v: f32) -> u32 {
        (v * self.k * self.text).round().max(8.0) as u32
    }
}

/// A row's control at the right of the list, its middle at `mid`.
#[allow(clippy::too_many_arguments)]
fn draw_control(
    c: &mut Canvas,
    geo: Geo,
    control: Control,
    value: &str,
    values: &[String],
    mid: f32,
    arrow_right: f32,
    picked: bool,
    dim: bool,
    font: Font,
    label_end: f32,
    yes_no: (&str, &str),
) {
    let ink = if picked {
        LILAC
    } else if dim {
        DIM
    } else {
        WHITE
    };
    let chevron_h = geo.s(17.0);
    match control {
        Control::Switch(on) => {
            // The word, then the switch at the right.
            let (x, wd, ht) = (geo.x(875.0), geo.s(61.0), geo.s(28.0));
            let track = if on {
                PINK
            } else if picked {
                (0x30, 0x41, 0x50)
            } else {
                (0x29, 0x34, 0x42)
            };
            c.capsule(x, mid - ht / 2.0, wd, ht, track);
            let r = ht / 2.0 - geo.s(3.0);
            let cx = if on { x + wd - ht / 2.0 } else { x + ht / 2.0 };
            c.disc(cx, mid, r, IVORY);
            c.text_right(
                geo.x(855.0),
                mid,
                if on { yes_no.0 } else { yes_no.1 },
                font,
                ink,
            );
        }
        Control::ReadOnly | Control::Action => {
            let end = geo.x(945.0);
            let shown = c.fitted(
                value,
                font,
                (end - label_end - geo.s(36.0)).max(geo.s(100.0)),
            );
            c.text_right(end, mid, &shown, font, ink);
        }
        Control::Choice => {
            // As Darner's: the value, its place in the list ("1 / 4"), then both arrows at the right.
            let left = geo.x(arrow_right - 36.0);
            let right = geo.x(arrow_right);
            let at = values.iter().position(|v| v == value);
            let mut end = geo.x(855.0);
            if let (Some(i), true) = (at, values.len() > 1) {
                let count = format!("{}  /  {}", i + 1, values.len());
                c.text_right(end, mid, &count, font, ink);
                end -= c.width(&count, font) + geo.s(26.0);
            }
            let room = (end - label_end - geo.s(40.0)).max(0.0);
            let shown = c.fitted(value, font, room);
            c.text_right(end, mid, &shown, font, ink);
            if values.len() > 1 {
                c.chevron(left, mid, chevron_h, false, ink);
                c.chevron(right, mid, chevron_h, true, ink);
            }
        }
    }
}

/// A button's word and its key at the foot, ending at `right`. Where it begins.
#[allow(clippy::too_many_arguments)]
fn foot_button(
    c: &mut Canvas,
    geo: Geo,
    right: f32,
    mid: f32,
    word: &str,
    key: char,
    pad: bool,
    px: u32,
) -> f32 {
    let r = geo.s(17.0) * geo.text;
    let gap = geo.s(14.0) * geo.text;
    let key_font = (HEAD_FACE, geo.px(19.0), 400);
    let boxed = |c: &mut Canvas, k: &str| {
        let kw = c.width(k, key_font);
        let key_w = kw + geo.s(22.0);
        c.outline(
            right - key_w,
            mid - r,
            right,
            mid + r,
            geo.s(2.0).max(1.0),
            WHITE,
            1.0,
        );
        c.text(right - key_w + geo.s(11.0), mid, k, key_font, WHITE);
        key_w
    };
    let key_w = if key == 'T' {
        boxed(c, if pad { "LB / RB" } else { "Q / E" })
    } else if pad {
        let cx = right - r;
        c.ring(cx, mid, r - geo.s(1.0), geo.s(2.2), WHITE);
        let k = key.to_string();
        let kf = (HEAD_FACE, geo.px(22.0), 400);
        let kw = c.width(&k, kf);
        c.text(cx - kw / 2.0, mid, &k, kf, WHITE);
        2.0 * r
    } else {
        boxed(
            c,
            match key {
                'A' => "ENTER",
                'X' => "SPACE",
                'Y' => "F",
                _ => "ESC",
            },
        )
    };
    let font = (HEAD_FACE, px, 400);
    let ww = c.width(word, font);
    let x = right - key_w - gap - ww;
    c.text(x, mid, word, font, WHITE);
    x
}

/// The picture of `v` for an output `w` x `h`.
fn paint(v: &View, w: u32, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    if w < 64 || h < 36 {
        return None;
    }
    let mut c = Canvas::new(w, h, v.chinese)?;
    let k = (w as f32 / 1920.0).min(h as f32 / 1080.0);
    let geo = Geo {
        k,
        ox: (w as f32 - 1920.0 * k) / 2.0,
        oy: (h as f32 - 1080.0 * k) / 2.0,
        text: v.text,
    };
    // The background: the plum gradient (darkest bottom left, lightest top right), see-through.
    {
        let alpha = (255.0 * (1.0 - f32::from(v.see) / 100.0)).round() as u8;
        let (fw, fh) = ((w.max(2) - 1) as f32, (h.max(2) - 1) as f32);
        let px = c.px();
        for y in 0..h as usize {
            let t = y as f32 / fh;
            let (l, r) = (mix_rgb(PLUM_TL, PLUM_BL, t), mix_rgb(PLUM_TR, PLUM_BR, t));
            for x in 0..w as usize {
                let col = mix_rgb(l, r, x as f32 / fw);
                let i = (y * w as usize + x) * 4;
                px[i..i + 4].copy_from_slice(&[col.2, col.1, col.0, alpha]);
            }
        }
    }
    let line_t = geo.s(1.5).max(1.0);
    let tab_font = (TITLE_FACE, geo.px(27.0), 400);
    let heading_font = (HEAD_FACE, geo.px(27.0), 500);
    let label_font = (BODY_FACE, geo.px(23.0), 400);
    let help_font = (BODY_FACE, geo.px(23.0), 400);
    let help_strong = (BODY_FACE, geo.px(23.0), 600);

    // Two restrained surfaces; no screen blur, shadows or animated backgrounds.
    c.round_rect(
        geo.x(18.0),
        geo.y(162.0),
        geo.x(1012.0),
        geo.y(950.0),
        geo.s(16.0),
        SURFACE,
        0.90,
    );
    c.round_rect(
        geo.x(1148.0),
        geo.y(162.0),
        geo.x(1898.0),
        geo.y(978.0),
        geo.s(16.0),
        SURFACE,
        0.90,
    );
    c.gradient(
        geo.x(34.0),
        geo.y(121.0),
        geo.x(985.0),
        geo.y(122.5),
        LILAC,
        PLUM_TL,
    );

    // Domain navigation shares the same root, input owner and compositor.
    let domain_font = (HEAD_FACE, geo.px(23.0), 500);
    let mut dx = geo.x(310.0);
    for (i, name) in v.domains.iter().enumerate() {
        let width = c.width(name, domain_font) + geo.s(32.0);
        if i == v.domain {
            c.round_rect(
                dx,
                geo.y(20.0),
                dx + width,
                geo.y(62.0),
                geo.s(9.0),
                LILAC,
                0.12,
            );
            c.rect(
                dx + geo.s(16.0),
                geo.y(61.0),
                dx + width - geo.s(16.0),
                geo.y(63.0),
                LILAC,
                1.0,
                true,
            );
        }
        c.text(
            dx + geo.s(16.0),
            geo.y(43.0),
            name,
            domain_font,
            if i == v.domain { WHITE } else { DIM },
        );
        dx += width + geo.s(6.0);
    }
    let qf = (BODY_FACE, geo.px(20.0), 400);
    let status = c.fitted(&v.status, qf, geo.s(500.0));
    c.text_right(geo.x(1870.0), geo.y(43.0), &status, qf, LILAC);
    c.text_right(geo.x(1870.0), geo.y(95.0), &v.query, qf, DIM);
    c.text_right(
        geo.x(1870.0),
        geo.y(132.0),
        "F10 CLOSE",
        (HEAD_FACE, geo.px(20.0), 600),
        PINK,
    );
    c.text(
        geo.x(34.0),
        geo.y(140.0),
        if v.pad { "LT / RT  Sections    LB / RB  Pages    Right stick  Details" } else { "HOME / END  Sections    Q / E  Pages    F5 Apply    F6 Cancel    Ctrl + Up / Down  Details" },
        qf,
        DIM,
    );
    // The title and the tabs.
    c.gradient_text(
        geo.x(33.0),
        geo.y(45.0),
        &v.title,
        (TITLE_FACE, geo.px(37.0), 400),
        WHITE,
        LILAC,
    );
    // As Darner's tab bar: a narrow strip over the list's width, each tab a light see-through
    // block as wide as its name, slanted at both sides, the tab shown white with dark letters.
    // What does not fit is hidden, faded out where it begins; the strip slides so the tab shown
    // is in sight. The keys that turn the tabs at both ends.
    let (ty0, ty1) = (geo.y(77.0), geo.y(112.0));
    let tmid = (ty0 + ty1) / 2.0;
    let (key_l, key_r) = if v.pad { ("LB", "RB") } else { ("Q", "E") };
    let (room0, room1) = (geo.x(76.0), geo.x(985.0));
    let (pad_x, gap, slant, fade) = (geo.s(15.0), geo.s(6.0), geo.s(6.0), geo.s(56.0));
    let widths: Vec<f32> = v
        .tabs
        .iter()
        .map(|n| c.width(n, tab_font) + 2.0 * pad_x)
        .collect();
    let mut starts = Vec::with_capacity(widths.len());
    let mut x = 0.0;
    for wd in &widths {
        starts.push(x);
        x += wd + gap;
    }
    let row_len = x - gap;
    let room = room1 - room0;
    let shown_end =
        starts[v.tab] + widths[v.tab] + if v.tab + 1 < widths.len() { fade } else { 0.0 };
    let shift = (shown_end - room).max(0.0).min((row_len - room).max(0.0));
    // The strip's ground before the tabs: what hidden parts and the fade go back to.
    let (sx0, sx1) = (0u32, ((room1 + slant * 2.0 + geo.s(400.0)) as u32).min(w));
    let (sy0, sy1) = (
        (ty0.floor() as u32).saturating_sub(1),
        (ty1.ceil() as u32 + 1).min(h),
    );
    let ground: Vec<[u8; 4]> = {
        let bits = c.px();
        (sy0..sy1)
            .flat_map(|y| (sx0..sx1).map(move |x| (x, y)))
            .map(|(x, y)| {
                let i = ((y * w + x) * 4) as usize;
                [bits[i], bits[i + 1], bits[i + 2], bits[i + 3]]
            })
            .collect()
    };
    for (i, name) in v.tabs.iter().enumerate() {
        let x0 = room0 + starts[i] - shift;
        let x1 = x0 + widths[i];
        if x1 <= room0 - slant || x0 >= room1 + slant {
            continue;
        }
        let active = i == v.tab;
        c.round_rect(
            x0,
            ty0,
            x1,
            ty1,
            geo.s(7.0),
            if active { LILAC } else { WHITE },
            if active { 0.19 } else { 0.04 },
        );
        let tw = c.width(name, tab_font);
        c.text(
            x0 + (widths[i] - tw) / 2.0,
            tmid,
            name,
            tab_font,
            if active { LILAC } else { DIM },
        );
    }
    // Past the ends: the ground again; just inside an end with more hidden past it, a fade to it.
    let (hidden_l, hidden_r) = (shift > 0.5, row_len - shift > room + 0.5);
    {
        let out = c.px();
        for y in sy0..sy1 {
            for x in sx0..sx1 {
                let fx = x as f32 + 0.5;
                let back = if fx < room0 || fx > room1 {
                    1.0
                } else if hidden_r && fx > room1 - fade {
                    (fx - (room1 - fade)) / fade
                } else if hidden_l && fx < room0 + fade {
                    ((room0 + fade) - fx) / fade
                } else {
                    0.0
                };
                if back > 0.0 {
                    let g = ground[((y - sy0) * (sx1 - sx0) + (x - sx0)) as usize];
                    let (i, k) = (((y * w + x) * 4) as usize, back.min(1.0));
                    for b in 0..3 {
                        out[i + b] =
                            (f32::from(out[i + b]) * (1.0 - k) + f32::from(g[b]) * k).round() as u8;
                    }
                    // GDI's letters leave the alpha at 0: the ground's is kept.
                    out[i + 3] = g[3].max(out[i + 3]);
                }
            }
        }
    }
    let right_key = (room0 + row_len.min(room) + geo.s(35.0)).min(room1 + geo.s(35.0));
    for (kname, kx) in [(key_l, geo.x(48.0)), (key_r, right_key)] {
        let kf = (HEAD_FACE, geo.px(19.0), 700);
        let kw = c.width(kname, kf);
        let (bw, bh) = ((kw + geo.s(12.0)).max(geo.s(30.0)), geo.s(22.0));
        c.rect(
            kx - bw / 2.0,
            tmid - bh / 2.0,
            kx + bw / 2.0,
            tmid + bh / 2.0,
            WHITE,
            1.0,
            true,
        );
        c.text(kx - kw / 2.0, tmid, kname, kf, INK);
    }

    // The list: rows always 68 high (the list scrolls), a heading 68 high with 30 before it.
    let (top, bottom) = (LIST_TOP, LIST_BOTTOM);
    let (ys, content_end, scroll) = line_positions(v);
    let (lx0, lx1): (f32, f32) = (33.0, 970.0);
    let arrow_right = 925.0;
    let yes_no = (t("menu.choice.on"), t("menu.choice.off"));
    let mut counter = (0, 0);
    for (i, (l, &(y0, y1))) in v.lines.iter().zip(&ys).enumerate() {
        if matches!(l, Line::Row { .. }) {
            counter.1 += 1;
            if i == v.picked {
                counter.0 = counter.1;
            }
        }
        let (y0, y1) = (y0 - scroll, y1 - scroll);
        if y0 < top - 0.5 || y1 > bottom + 0.5 {
            continue;
        }
        // A heading is not left at the foot without its first row.
        if matches!(l, Line::Heading(_))
            && ys
                .get(i + 1)
                .is_some_and(|&(_, next)| next - scroll > bottom + 0.5)
        {
            continue;
        }
        let mid = geo.y((y0 + y1) / 2.0);
        match l {
            Line::Heading(title) => {
                let title = c.fitted(title, heading_font, geo.s(lx1 - lx0 - 24.0));
                c.text(
                    geo.x(lx0 + 16.0),
                    geo.y(y0 + 29.0),
                    &title,
                    heading_font,
                    DIM,
                )
            }
            Line::Row {
                label,
                value,
                values,
                control,
                dim,
                pending,
            } => {
                let picked = i == v.picked;
                let ink = if picked {
                    WHITE
                } else if *dim {
                    DIM
                } else {
                    WHITE
                };
                if picked {
                    c.round_rect(
                        geo.x(lx0),
                        geo.y(y0 + 2.0),
                        geo.x(lx1),
                        geo.y(y1 - 2.0),
                        geo.s(9.0),
                        LILAC,
                        0.12,
                    );
                    c.round_border(
                        geo.x(lx0),
                        geo.y(y0 + 2.0),
                        geo.x(lx1),
                        geo.y(y1 - 2.0),
                        geo.s(9.0),
                        LILAC,
                        0.34,
                    );
                } else {
                    c.rect(
                        geo.x(lx0),
                        geo.y(y1) - line_t,
                        geo.x(950.0),
                        geo.y(y1),
                        WHITE,
                        0.06,
                        false,
                    );
                }
                if *pending {
                    c.disc(geo.x(lx0 + 7.0), mid, geo.s(3.5), PINK);
                }
                let label = c.fitted(label, label_font, geo.s(430.0));
                c.text(geo.x(lx0 + 16.0), mid, &label, label_font, ink);
                let label_end = geo.x(lx0 + 16.0) + c.width(&label, label_font);
                draw_control(
                    &mut c,
                    geo,
                    *control,
                    value,
                    values,
                    mid,
                    arrow_right,
                    picked,
                    *dim,
                    label_font,
                    label_end,
                    yes_no,
                );
            }
        }
    }
    // Where the row picked is in the list, under it at the left: "17 / 24".
    if counter.0 > 0 {
        let (cf, cy) = ((BODY_FACE, geo.px(23.0), 400), geo.y(879.0));
        let here = counter.0.to_string();
        let rest = format!("  /  {}", counter.1);
        c.text(geo.x(lx0), cy, &here, cf, WHITE);
        let hw = c.width(&here, cf);
        c.text(geo.x(lx0) + hw, cy, &rest, cf, DIM);
    }
    // More above or below: a thin light bar at the list's right, as long as the part shown.
    let total = content_end - top;
    if total > bottom - top + 0.5 {
        let (bx0, bx1) = (geo.x(978.0), geo.x(985.0));
        let shown = (bottom - top) / total;
        let t0 = top + (bottom - top) * (scroll / total);
        let t1 = (t0 + (bottom - top) * shown).min(bottom);
        c.rect(bx0, geo.y(t0), bx1, geo.y(t1), WHITE, 0.3, true);
    }

    // The help on the right: the title level with the first heading, a pink line under it,
    // then the text 39 a line.
    let (hx0, hx1): (f32, f32) = (1182.0, 1869.0);
    let mut hy = top;
    let help_title = c.fitted(&v.help_title, heading_font, geo.s(hx1 - hx0));
    c.text(
        geo.x(hx0),
        geo.y(hy + 35.0),
        &help_title,
        heading_font,
        WHITE,
    );
    c.rect(
        geo.x(hx0),
        geo.y(hy + 63.0),
        geo.x(hx1),
        geo.y(hy + 63.0) + line_t,
        PINK,
        0.9,
        true,
    );
    hy += 109.0;
    let step = 39.0 * v.text;
    let mut detail = Vec::new();
    for line in c.wrap(&v.help_text, help_font, geo.s(hx1 - hx0)) {
        detail.push((line, help_font, WHITE, false));
    }
    // Keep persistence/application/provider evidence before the long choices list.
    for note in &v.notes {
        let (warn, plain) = note.split_once('\t').unwrap_or((note.as_str(), ""));
        for (part, ink, font) in [
            (warn, PINK, (BODY_FACE, geo.px(23.0), 400)),
            (plain, WHITE, help_font),
        ] {
            for line in c.wrap(part, font, geo.s(hx1 - hx0)) {
                detail.push((line, font, ink, false));
            }
        }
    }
    let mut choosing_line = None;
    if v.options.len() > 1 {
        detail.push((v.words.options.clone(), help_strong, WHITE, false));
        for (n, (o, current)) in v.options.iter().enumerate() {
            if v.choosing == Some(n) {
                choosing_line = Some(detail.len());
            }
            let font = if *current { help_strong } else { help_font };
            for line in c.wrap(o, font, geo.s(hx1 - hx0 - 26.0)) {
                detail.push((
                    line,
                    font,
                    if *current { IVORY } else { WHITE },
                    v.choosing == Some(n),
                ));
            }
        }
    }
    let detail_bottom = if v.graph.is_empty() { 940.0 } else { 795.0 };
    let visible = (((detail_bottom - hy) / step).floor() as usize).max(1);
    let offset = choosing_line
        .map_or(v.detail, |line| line.saturating_sub(visible - 1))
        .min(detail.len().saturating_sub(visible));
    for (line, font, ink, chosen) in detail.iter().skip(offset).take(visible) {
        if *chosen {
            c.rect(
                geo.x(hx0),
                geo.y(hy - 19.0),
                geo.x(hx1),
                geo.y(hy + 19.0),
                WHITE,
                0.25,
                true,
            );
        }
        c.text(geo.x(hx0 + 10.0), geo.y(hy), line, *font, *ink);
        hy += step;
    }
    if detail.len() > visible {
        let text = format!(
            "Details {}–{} / {} · Ctrl+Up/Down or right stick",
            offset + 1,
            (offset + visible).min(detail.len()),
            detail.len()
        );
        let text = c.fitted(&text, qf, geo.s(hx1 - hx0));
        c.text(geo.x(hx0), geo.y(966.0), &text, qf, DIM);
    }

    // The foot: what the menu says, and the buttons.
    let foot_mid = geo.y(1036.0);
    let foot_px = geo.px(22.0);
    let mut right = geo.x(1884.0);
    for (word, key) in v.words.buttons.iter().rev() {
        right = foot_button(&mut c, geo, right, foot_mid, word, *key, v.pad, foot_px);
        right -= geo.s(36.0);
    }
    if let Some(note) = &v.foot_note {
        let f = (BODY_FACE, geo.px(24.0), 400);
        let beside = right - geo.x(33.0);
        let (mid, room) = if c.width(note, f) <= beside {
            (foot_mid, beside)
        } else {
            (geo.y(990.0), geo.s(1851.0))
        };
        let note = c.fitted(note, f, room);
        c.text(geo.x(33.0), mid, &note, f, PINK);
    }

    if !v.graph.is_empty() {
        let peak = v.graph.iter().copied().fold(33.3f32, f32::max);
        let step = geo.s(680.0) / v.graph.len() as f32;
        for (i, ms) in v.graph.iter().enumerate() {
            let x = geo.x(1182.0) + i as f32 * step;
            let bottom = geo.y(928.0);
            c.rect(
                x,
                bottom - geo.s(90.0) * ms / peak,
                x + (step - 1.0).max(1.0),
                bottom,
                PINK,
                0.75,
                true,
            );
        }
    }
    if let Some((title, detail)) = &v.modal {
        c.rect(0.0, 0.0, w as f32, h as f32, INK, 0.90, true);
        c.rect(
            geo.x(360.0),
            geo.y(360.0),
            geo.x(1560.0),
            geo.y(720.0),
            PLUM_TL,
            1.0,
            true,
        );
        let title_font = (HEAD_FACE, geo.px(46.0), 600);
        c.text(geo.x(410.0), geo.y(425.0), title, title_font, WHITE);
        let mut y = 510.0;
        for line in c.wrap(detail, help_font, geo.s(1090.0)) {
            c.text(geo.x(410.0), geo.y(y), &line, help_font, WHITE);
            y += 42.0;
        }
    }
    // Reset the tab? Over all of it.
    if v.ask_reset {
        c.rect(0.0, 0.0, w as f32, h as f32, INK, 0.94, true);
        let big = (HEAD_FACE, geo.px(80.0), 400);
        let mut yy = 448.0;
        for l in c.wrap(&v.words.reset_title, big, geo.s(900.0)) {
            c.text(geo.x(480.0), geo.y(yy), &l, big, WHITE);
            yy += 86.0;
        }
        let ly = yy - 86.0 + 53.0;
        c.gradient(
            geo.x(480.0),
            geo.y(ly),
            geo.x(1130.0),
            geo.y(ly) + geo.s(2.0).max(1.0),
            PINK,
            mix_rgb(PINK, PLUM_TL, 0.8),
        );
        let mut ty = ly + 45.0;
        for l in c.wrap(&v.words.reset_text, help_font, geo.s(620.0)) {
            c.text(geo.x(480.0), geo.y(ty), &l, help_font, WHITE);
            ty += 39.0;
        }
        let mut right = geo.x(1884.0);
        right = foot_button(
            &mut c,
            geo,
            right,
            foot_mid,
            &v.words.no,
            'B',
            v.pad,
            foot_px,
        );
        right -= geo.s(36.0);
        foot_button(
            &mut c,
            geo,
            right,
            foot_mid,
            &v.words.yes,
            'A',
            v.pad,
            foot_px,
        );
    }
    Some((w, h, c.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_entry_defers_startup_to_the_launcher() {
        let mut s = super::super::test_state(Default::default());
        s.menu.center.domain = Domain::Interface;
        s.menu.look.tab = 1;
        let items = rows(&tabs(&s)[1]);
        let restart = items
            .iter()
            .position(|i| matches!(i, Item::Restart))
            .unwrap();
        s.menu.look.row = vec![0, restart];
        let shown = view(&s);
        assert!(shown.lines.iter().any(|line| matches!(line,
            Line::Row { label, control: Control::ReadOnly, dim: true, .. }
            if label == "Restart through Launcher")));
        act_on(&mut s, CONFIRM);
        assert!(
            s.menu
                .note
                .as_deref()
                .unwrap()
                .contains("press Play in ARGENLARP Launcher")
        );
    }

    #[test]
    fn untested_tabs() {
        assert_eq!(untested_tab("shadow_soft_shadows"), 1);
        assert_eq!(untested_tab("rt_local_shadows"), 1);
        assert_eq!(untested_tab("water_quality"), 3);
        assert_eq!(untested_tab("texture_distance_hd_models"), 2);
        assert_eq!(untested_tab("object_detail_distance"), 2);
        assert_eq!(untested_tab("lighting_quality"), 0);
    }

    #[test]
    fn controls_tab_includes_keyboard_driving_toggle() {
        let controls = LAYOUT
            .iter()
            .find(|(tab, _)| *tab == "look.tab.controls")
            .expect("controls tab");
        assert!(
            controls
                .1
                .iter()
                .any(|(_, items)| items.contains(&"*keyboard_driving"))
        );
    }

    #[test]
    fn migration_places_every_setting_once_and_keeps_graphics_actions_explicit() {
        let mut s = super::super::test_state(Default::default());
        let mut counts = vec![0; s.opts.len()];
        for domain in super::super::center::DOMAINS {
            s.menu.center.domain = domain;
            for tab in tabs(&s) {
                for item in rows(&tab) {
                    if let Item::Opt(i) = item {
                        counts[i] += 1;
                    }
                }
            }
        }
        for (opt, count) in s.opts.iter().zip(counts) {
            assert_eq!(count, 1, "{} must remain reachable once", opt.def.key);
        }
        s.menu.center.domain = Domain::Graphics;
        for action in [LEFT, RIGHT, RESET] {
            act_on(&mut s, action);
            assert!(!transaction::busy(&s), "arrows/reset cannot invoke Apply");
        }
    }

    #[test]
    fn graphics_pages_keep_supported_controls_reachable_and_every_page_can_apply() {
        let mut s = super::super::test_state(Default::default());
        s.menu.center.domain = Domain::Graphics;
        let graphics = tabs(&s);
        for name in [
            "Rendering",
            "Graphics",
            "World & Geometry",
            "Textures & Streaming",
            "Profiles",
        ] {
            let tab = graphics.iter().find(|t| t.name == name).expect(name);
            let items = rows(tab);
            assert!(items.contains(&Item::Action(Action::Apply)), "{name}");
            assert!(items.contains(&Item::Action(Action::Cancel)), "{name}");
        }
        let textures = graphics
            .iter()
            .find(|t| t.name == "Textures & Streaming")
            .unwrap();
        assert!(
            rows(textures)
                .iter()
                .any(|i| matches!(i, Item::Opt(o) if s.opts[*o].def.key == "texture_detail"))
        );
        for tab in &graphics {
            for item in rows(tab) {
                if let Item::Opt(o) = item {
                    assert!(
                        s.opts[o].def.unavailable_reason().is_none(),
                        "{}",
                        s.opts[o].def.key
                    );
                }
            }
        }
    }

    #[test]
    fn moving_focus_uses_the_actual_scroll_and_preserves_reduced_motion() {
        let mut v = sample(false);
        v.lines
            .extend((0..20).map(|_| v.lines[1].clone()).collect::<Vec<_>>());
        v.picked = v.lines.len() - 1;
        let target = motion_target(&v);
        assert!(target.focus[1] >= LIST_TOP);
        assert!(target.focus[1] + target.focus[3] <= LIST_BOTTOM);
        assert_eq!(target.policy, larp_gpu::overlay::motion::Policy::Off);
        v.modal = Some(("Confirm".into(), "Keep changes".into()));
        assert_eq!(motion_target(&v).focus, [0.0; 4]);
    }

    #[test]
    fn reset_modal_does_not_invoke_apply_or_allow_domain_escape() {
        let mut s = super::super::test_state(Default::default());
        s.opts[0].wanted = Some(0);
        act_on(&mut s, RESET_ALL);
        assert!(s.menu.look.ask_reset);
        assert!(super::super::center::input(
            &mut s,
            super::super::center::NEXT_DOMAIN,
            &[]
        ));
        assert_eq!(s.menu.center.domain, Domain::Graphics);
        act_on(&mut s, CONFIRM);
        assert!(!s.menu.look.ask_reset);
        assert!(!transaction::busy(&s));
        assert_eq!(s.opts[0].wanted, Some(0));
    }

    #[test]
    fn empty_search_can_switch_pages_and_back_keeps_the_discard_guard() {
        let mut s = super::super::test_state(Default::default());
        let i = s
            .opts
            .iter()
            .position(|o| o.def.key == "resolution")
            .unwrap();
        transaction::stage(&mut s, i, Some(0));
        s.menu.center.query = "no setting matches this query".into();
        act_on(&mut s, NEXT_PAGE);
        assert_eq!(s.menu.look.tab, 1);
        act_on(&mut s, BACK);
        assert!(s.menu.center.ask_discard);
        assert_eq!(transaction::count(&s), 1);
    }

    fn sample(ask_reset: bool) -> View {
        let row = |label: &str, control| Line::Row {
            label: label.into(),
            value: "b".into(),
            values: vec!["a".into(), "b".into()],
            control,
            dim: false,
            pending: true,
        };
        View {
            chinese: false,
            title: "LARP SETTINGS".into(),
            tabs: (0..7).map(|i| format!("TAB NUMBER {i}")).collect(),
            tab: 5,
            lines: vec![
                Line::Heading("H".into()),
                row("one", Control::Choice),
                row("two", Control::Switch(true)),
            ],
            picked: 1,
            help_title: "T".into(),
            help_text: "some help text that wraps".into(),
            options: vec![("a".into(), true), ("b".into(), false)],
            choosing: None,
            notes: vec!["note\tplain".into()],
            foot_note: Some("pending".into()),
            pad: false,
            ask_reset,
            domains: super::super::center::NAMES
                .iter()
                .map(|n| (*n).into())
                .collect(),
            domain: 1,
            query: "/ Search".into(),
            graph: Vec::new(),
            modal: None,
            detail: 0,
            see: 20,
            text: 1.0,
            motion: larp_gpu::overlay::motion::Policy::Off,
            status: "Custom · SAVED".into(),
            words: Words {
                options: "Options".into(),
                buttons: [
                    ('Y', "RESET ALL"),
                    ('X', "RESET"),
                    ('T', "TAB"),
                    ('A', "SELECT"),
                    ('B', "BACK"),
                ]
                .map(|(k, w)| (w.to_owned(), k)),
                reset_title: "RESET?".into(),
                reset_text: "text".into(),
                yes: "YES".into(),
                no: "NO".into(),
            },
        }
    }

    #[test]
    fn paints() {
        for (width, height) in [
            (1920, 1080),
            (1600, 900),
            (1280, 720),
            (960, 540),
            (800, 600),
        ] {
            for ask in [false, true] {
                let (w, h, px) = paint(&sample(ask), width, height).expect("painted");
                assert_eq!((w, h), (width, height));
                assert_eq!(px.len(), (w * h) as usize);
                assert!(px.iter().any(|p| p[3] == 255));
            }
        }
        // The background is see-through.
        let (_, _, px) = paint(&sample(false), 1280, 720).unwrap();
        assert!(px.iter().any(|p| p[3] == 204));
    }

    #[test]
    fn long_unspaced_diagnostics_wrap_and_choosing_can_reach_the_last_value() {
        let mut canvas = Canvas::new(1280, 720, false).unwrap();
        let font = (BODY_FACE, 18, 400);
        for line in canvas.wrap(&"0123456789abcdef".repeat(8), font, 180.0) {
            assert!(canvas.width(&line, font) <= 181.0);
        }
        let mut v = sample(false);
        v.text = 1.4;
        v.options = (0..80).map(|i| (format!("Value {i}"), i == 79)).collect();
        v.choosing = Some(79);
        v.modal = Some((
            "Confirm display mode".into(),
            "Enter keeps it. Escape restores the previous mode.".into(),
        ));
        assert!(paint(&v, 960, 540).is_some());
    }

    /// A picture of the look in `LARP_MENU_SHOT` (a .ppm file), to compare with Darner's.
    #[test]
    #[ignore = "writes a picture; run with LARP_MENU_SHOT"]
    fn look_picture() {
        let Some(path) = std::env::var_os("LARP_MENU_SHOT") else {
            return;
        };
        let (w, h, px) = paint(&sample(false), 1920, 1080).unwrap();
        let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in px {
            ppm.extend_from_slice(&p[..3]);
        }
        std::fs::write(path, ppm).unwrap();
    }

    /// Opt-in evidence using actual settings and sampled diagnostic pages.
    /// LARP_MENU_SHOT names an external directory; no game files are needed.
    #[test]
    #[ignore = "writes UI evidence; run alone with LARP_MENU_SHOT naming an external directory"]
    fn runtime_center_layout_evidence() {
        let root = std::path::PathBuf::from(
            std::env::var_os("LARP_MENU_SHOT").expect("external output directory"),
        );
        larp_core::ensure_outside_repo(&root).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let mut s = super::super::test_state(Default::default());
        s.menu.inspector.report = diagnostics::collect();
        for (name, domain, tab) in [
            ("home", Domain::Home, 0),
            ("graphics", Domain::Graphics, 0),
            ("profiles", Domain::Graphics, 8),
            ("textures", Domain::Graphics, 7),
            ("world", Domain::Graphics, 6),
            ("quality", Domain::Graphics, 5),
            ("memory", Domain::Graphics, 3),
            ("developer", Domain::Developer, 0),
            ("performance", Domain::Developer, 1),
            ("events", Domain::Developer, 6),
            ("controls", Domain::Controls, 0),
            ("interface", Domain::Interface, 1),
            ("experimental", Domain::Experimental, 0),
        ] {
            super::super::center::open(&mut s, domain);
            s.menu.look.tab = tab;
            for (w, h) in [(1920, 1080), (1600, 900), (1280, 720), (960, 540)] {
                let v = view(&s);
                let started = std::time::Instant::now();
                let (_, _, pixels) = paint(&v, w, h).unwrap();
                println!(
                    "{name} {w}x{h}: {:.2} ms CPU raster",
                    started.elapsed().as_secs_f64() * 1000.0
                );
                let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
                for pixel in pixels {
                    ppm.extend_from_slice(&pixel[..3]);
                }
                std::fs::write(root.join(format!("{name}-{w}x{h}.ppm")), ppm).unwrap();
            }
        }
    }
}
