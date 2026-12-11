//! ArgenLARP's F10 appearance/navigation with VODKA's settings and native input owner.
//! GPL-3.0-or-later. Built only in the separate VODKA UI integration checkout.
mod appearance;
mod compositor;
mod layout;
mod motion;
mod tokens;
pub(super) mod window;

use super::{BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, Pick, RIGHT, State, UP};
use appearance::{Control, Line, View, Words};
use larp_game::settings::{Page, When};
use std::{cell::RefCell, collections::BTreeMap};

const DOMAINS: [&str; 6] = [
    "Overview",
    "Graphics",
    "Diagnostics",
    "Controls",
    "Interface",
    "Advanced",
];
const PROFILES: [&str; 6] = [
    "Quality",
    "Balanced",
    "Performance",
    "Custom 1",
    "Custom 2",
    "Custom 3",
];
#[derive(Default)]
pub(super) struct Center {
    domain: usize,
    tab: usize,
    row: usize,
    edit: Option<usize>,
    pending: BTreeMap<usize, Pick>,
    previous_keys: Vec<u8>,
    query: String,
    searching: bool,
    ask_discard: bool,
    slot: usize,
    confirm_save: bool,
    detail: usize,
    focus_wait: bool,
    pointer_down: bool,
    painter: RefCell<Option<window::Painter>>,
}

impl Center {
    fn graphics(&self) -> bool {
        self.domain == 1 || self.domain == 5
    }
}

#[derive(Clone, Copy)]
enum Item {
    Option(usize),
    Apply,
    Cancel,
    Reload,
    Defaults,
    Quality,
    Balanced,
    Performance,
    Slot,
    Save,
    Load,
    Read(&'static str, &'static str),
}

fn tabs(domain: usize) -> Vec<&'static str> {
    match domain {
        1 => vec![
            "Rendering",
            "Graphics",
            "World & Geometry",
            "Textures & Streaming",
            "Profiles",
        ],
        2 => vec![
            "Overview",
            "Performance",
            "Shaders",
            "Pipelines",
            "Resources",
            "Streaming",
            "Events",
        ],
        3 => vec!["Mouse & Keyboard", "Bindings"],
        4 => vec!["Appearance", "Runtime"],
        5 => vec!["Quality", "Shadows", "Textures", "Water"],
        _ => vec!["Runtime Center"],
    }
}

fn list(s: &State) -> Vec<Item> {
    let c = &s.menu.center;
    let mut rows = Vec::new();
    if c.graphics() {
        rows.extend([Item::Apply, Item::Cancel]);
    }
    if c.domain == 1 && c.tab == 4 {
        rows.extend([
            Item::Quality,
            Item::Balanced,
            Item::Performance,
            Item::Slot,
            Item::Save,
            Item::Load,
            Item::Reload,
            Item::Defaults,
        ]);
        return rows;
    }
    for (i, opt) in s.opts.iter().enumerate() {
        if opt.def.at_launch() {
            continue;
        }
        let key = opt.def.key;
        let category = if key.contains("shadow") || key.starts_with("rt_") {
            1
        } else if key.starts_with("water") || key.starts_with("volumetrics") {
            3
        } else if key.starts_with("tex_")
            || key.contains("texture")
            || key.contains("lod")
            || key.contains("mip")
            || key.contains("cull")
        {
            2
        } else {
            0
        };
        let include = if c.domain == 5 {
            opt.def.page == Page::Untested && category == c.tab
        } else if c.domain == 1 && opt.def.page == Page::Picture {
            match c.tab {
                0 => [
                    "display_mode",
                    "hdr",
                    "frame_rate",
                    "upscaler",
                    "upscaler_mode",
                    "frame_generation",
                    "frame_generator",
                    "reflex",
                ]
                .contains(&key),
                1 => [
                    "upscaler_sharpening",
                    "upscaler_sharpener",
                    "ray_reconstruction",
                    "taa",
                    "gamma",
                    "motion_blur",
                    "motion_blur_limit",
                    "motion_blur_scale",
                    "depth_of_field",
                    "vignette",
                    "aim_vignette",
                    "dark_edges",
                    "heat_haze",
                    "sync_interval",
                ]
                .contains(&key),
                2 => [
                    "draw_scale",
                    "crowd_density",
                    "traffic_density",
                    "first_person",
                ]
                .contains(&key),
                3 => ["texture_detail", "scaling_mode"].contains(&key),
                _ => false,
            }
        } else {
            false
        };
        if include {
            rows.push(Item::Option(i));
        }
    }
    if c.domain == 0 {
        rows.extend([
            Item::Read("Runtime", "VODKA v0.5.4 + ArgenLARP F10"),
            Item::Read("Graphics", "Home / End: switch section"),
            Item::Read("Your interface", "Original ArgenLARP F10 painter"),
            Item::Read("Input owner", "VODKA native F10 / F9 unchanged"),
        ]);
    }
    if c.domain == 2 {
        rows.extend([
            Item::Read("Provider", "VODKA native logs and F9 HUD"),
            Item::Read("Live inspection API", "Unavailable in this UI-only port"),
            Item::Read(
                "Native / displayed FPS",
                "Use native F9; no numbers fabricated",
            ),
            Item::Read("Shader / PSO inspection", "Use actual VODKA log output"),
        ]);
    }
    if c.domain == 4 {
        rows.extend([
            Item::Read("Appearance", "Original ArgenLARP runtime center"),
            Item::Read("Rendering", "Owned Windows UI / original GDI painter"),
            Item::Read("Resolution", "Launch-only: use ArgenLARP launcher"),
            Item::Read("GPU / cache / shader implementation", "Unmodified VODKA"),
        ]);
    }
    rows
}

fn selected(s: &State, i: usize) -> Pick {
    s.menu
        .center
        .pending
        .get(&i)
        .copied()
        .unwrap_or(s.opts[i].wanted)
}

fn set_pending(s: &mut State, i: usize, to: Pick) {
    let opt = &s.opts[i];
    if opt.env.is_some() {
        s.menu.note =
            Some("Fixed by the launch environment; use the launcher to change it.".into());
        return;
    }
    if to.is_some_and(|p| p >= opt.def.choices.len()) {
        return;
    }
    if super::hidden(opt.def, super::index(to)) {
        s.menu.note = Some("This choice is unavailable for the current console profile.".into());
        return;
    }
    if to == opt.wanted {
        s.menu.center.pending.remove(&i);
    } else {
        s.menu.center.pending.insert(i, to);
    }
}

fn apply(s: &mut State) {
    let proposed = |key: &str| {
        s.opts
            .iter()
            .enumerate()
            .find(|(_, o)| o.def.key == key)
            .and_then(|(i, o)| {
                o.env
                    .as_ref()
                    .map(|v| v.1)
                    .or_else(|| selected(s, i).map(|p| o.def.choices[p].value))
            })
    };
    if proposed("upscaler") == Some(0.0) && proposed("frame_generation").is_some_and(|v| v > 0.0) {
        s.menu.note = Some("Frame generation requires an active upscaler. Nothing saved.".into());
        return;
    }
    if proposed("frame_generator") == Some(2.0)
        && proposed("frame_generation").is_some_and(|v| v > 1.0)
    {
        s.menu.note = Some("FSR generation supports 2x. Nothing saved.".into());
        return;
    }
    // Publish runtime changes only after the complete INI transaction succeeds.
    let mut file = super::file::File::parse(&s.file.text());
    for (&i, &to) in &s.menu.center.pending {
        let def = s.opts[i].def;
        file.set(
            def.key,
            to.map_or("default", |p| def.choices[p].text),
            def.page,
        );
    }
    if let Err(error) = super::save(&s.path, &file.text()) {
        s.menu.note = Some(format!("Save failed; nothing applied: {error}"));
        return;
    }
    s.file = file;
    let pending = std::mem::take(&mut s.menu.center.pending);
    let count = pending.len();
    for (i, to) in pending {
        let opt = &mut s.opts[i];
        let def = opt.def;
        opt.wanted = to;
        match opt.when(s.live) {
            When::Now | When::Reset if !def.target.in_block() => {
                opt.running = to;
                super::super::ours(def.target, to.map(|p| def.choices[p].value));
            }
            When::Now | When::Reset => {
                opt.queued = Some(to);
                super::QUEUED.store(true, std::sync::atomic::Ordering::Release);
            }
            When::Start(_) => {}
        }
    }
    s.menu.note = Some(format!(
        "Saved {count} setting(s); runtime apply/restart policy preserved."
    ));
    println!("ARGENLARP_F10 applied {count} VODKA setting(s)");
}

fn preset(s: &mut State, mode: usize) {
    let pairs = match mode {
        0 => [("upscaler_mode", "quality"), ("texture_detail", "full")],
        1 => [
            ("upscaler_mode", "balanced"),
            ("texture_detail", "1 level down"),
        ],
        _ => [
            ("upscaler_mode", "ultra performance"),
            ("texture_detail", "2 levels down"),
        ],
    };
    for (key, value) in pairs {
        if let Some((i, opt)) = s.opts.iter().enumerate().find(|(_, o)| o.def.key == key) {
            let to = opt.def.choices.iter().position(|c| c.text == value);
            set_pending(s, i, to);
        }
    }
}

fn profile_path(s: &State) -> std::path::PathBuf {
    s.path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("argenlarp/profiles")
        .join(format!(
            "{}.ini",
            PROFILES[s.menu.center.slot]
                .to_lowercase()
                .replace(' ', "-")
        ))
}
fn profile(s: &mut State, write: bool) {
    let path = profile_path(s);
    if write {
        if !s.menu.center.confirm_save {
            s.menu.center.confirm_save = true;
            s.menu.note = Some("Press Save named profile again to confirm replacement.".into());
            return;
        }
        let mut text = String::from("[argenlarp-graphics]\nversion = 1\n[settings]\n");
        for (i, opt) in s
            .opts
            .iter()
            .enumerate()
            .filter(|(_, o)| !o.def.at_launch())
        {
            let value = selected(s, i).map_or("default", |p| opt.def.choices[p].text);
            text.push_str(&format!("{} = {value}\n", opt.def.key));
        }
        let result =
            std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| super::save(&path, &text));
        s.menu.note = Some(result.map_or_else(
            |e| format!("Profile save failed: {e}"),
            |_| format!("Profile saved: {}", path.display()),
        ));
        s.menu.center.confirm_save = false;
    } else {
        let result = (|| -> Result<Vec<(usize, Pick)>, String> {
            let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
            if meta.len() > 65536 {
                return Err("Profile exceeds 64 KiB".into());
            }
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            if !text.starts_with("[argenlarp-graphics]\nversion = 1\n") {
                return Err("Unsupported profile version".into());
            }
            let mut seen = std::collections::HashSet::new();
            let mut picks = Vec::new();
            for entry in super::file::File::parse(&text).entries() {
                if entry.key == "version" {
                    continue;
                }
                if !seen.insert(entry.key.to_owned()) {
                    return Err(format!("Duplicate {}", entry.key));
                }
                let Some((i, opt)) = s
                    .opts
                    .iter()
                    .enumerate()
                    .find(|(_, o)| o.def.key == entry.key && !o.def.at_launch())
                else {
                    return Err(format!("Unsupported {}", entry.key));
                };
                let to = super::super::parse(opt.def, entry.value)
                    .ok_or_else(|| format!("Invalid {}", entry.key))?;
                if opt.env.is_some() {
                    return Err(format!("{} is fixed by the environment", entry.key));
                }
                picks.push((i, to));
            }
            Ok(picks)
        })();
        match result {
            Ok(picks) => {
                for (i, p) in picks {
                    set_pending(s, i, p);
                }
                s.menu.note = Some("Profile staged. Apply or Cancel pending graphics.".into());
            }
            Err(e) => s.menu.note = Some(format!("Profile unchanged: {e}")),
        }
    }
}

pub(super) fn can_close(s: &mut State) -> bool {
    if s.menu.center.pending.is_empty() {
        return true;
    }
    s.menu.center.ask_discard = true;
    false
}
pub(super) fn opened(s: &mut State) {
    if s.menu.center.painter.borrow().is_none() {
        s.menu.center.domain = 1;
    }
    s.menu.center.edit = None;
    s.menu.center.query.clear();
    s.menu.center.previous_keys = vec![0x79];
    s.menu.center.searching = false;
    s.menu.center.ask_discard = false;
    s.menu.center.focus_wait = false;
    s.menu.center.pointer_down = false;
    OPEN.store(true, std::sync::atomic::Ordering::Release);
}
pub(super) fn close(s: &mut State) {
    s.menu.center.pending.clear();
    s.menu.center.ask_discard = false;
    s.menu.center.pointer_down = false;
    if let Some(painter) = s.menu.center.painter.borrow().as_ref() {
        painter.hide();
    }
    OPEN.store(false, std::sync::atomic::Ordering::Release);
    println!("ARGENLARP_F10 closed");
}

pub(super) fn raw_input(s: &mut State, keys: &[u8]) -> bool {
    if s.menu.center.focus_wait {
        s.menu.center.previous_keys = keys.to_vec();
        if keys.is_empty() {
            s.menu.center.focus_wait = false;
        }
        return true;
    }
    let pressed: Vec<_> = keys
        .iter()
        .copied()
        .filter(|k| !s.menu.center.previous_keys.contains(k))
        .collect();
    s.menu.center.previous_keys = keys.to_vec();
    if s.menu.center.ask_discard {
        return false;
    }
    if pressed.contains(&0x74) {
        apply(s);
        return true;
    }
    if pressed.contains(&0x75) {
        s.menu.center.pending.clear();
        s.menu.note = Some("Pending graphics discarded.".into());
        return true;
    }
    if keys.iter().any(|k| matches!(k, 0x11 | 0xA2 | 0xA3)) {
        if pressed.contains(&0x26) {
            s.menu.center.detail = s.menu.center.detail.saturating_sub(1);
            return true;
        }
        if pressed.contains(&0x28) {
            s.menu.center.detail = s.menu.center.detail.saturating_add(1).min(1000);
            return true;
        }
    }
    if pressed.contains(&0x24) || pressed.contains(&0x23) {
        s.menu.center.domain =
            (s.menu.center.domain + if pressed.contains(&0x24) { 5 } else { 1 }) % 6;
        s.menu.center.tab = 0;
        s.menu.center.row = 0;
        s.menu.center.edit = None;
        return true;
    }
    if pressed.contains(&0x51) || pressed.contains(&0x45) {
        let n = tabs(s.menu.center.domain).len();
        s.menu.center.tab =
            (s.menu.center.tab + if pressed.contains(&0x51) { n - 1 } else { 1 }) % n;
        s.menu.center.row = 0;
        s.menu.center.edit = None;
        return true;
    }
    if pressed.contains(&0xBF) {
        s.menu.center.searching = !s.menu.center.searching;
        return true;
    }
    if s.menu.center.searching {
        let mut changed = false;
        for key in pressed {
            match key {
                0x08 => {
                    s.menu.center.query.pop();
                    changed = true
                }
                0x41..=0x5A | 0x30..=0x39 if s.menu.center.query.len() < 48 => {
                    s.menu.center.query.push((key as char).to_ascii_lowercase());
                    changed = true
                }
                0x20 => {
                    s.menu.center.query.push(' ');
                    changed = true
                }
                _ => {}
            }
        }
        if changed {
            s.menu.center.row = 0;
        }
        return changed;
    }
    false
}

fn reload(s: &mut State) {
    if !s.menu.center.pending.is_empty() {
        s.menu.note = Some("Apply or Cancel pending changes before Reload.".into());
        return;
    }
    let result = (|| -> Result<super::super::file::File, String> {
        let meta = std::fs::metadata(&s.path).map_err(|e| e.to_string())?;
        if meta.len() > 1024 * 1024 {
            return Err("Settings exceed 1 MiB".into());
        }
        let text = std::fs::read_to_string(&s.path).map_err(|e| e.to_string())?;
        let file = super::super::file::File::parse(&text);
        for entry in file.entries() {
            if let Some(opt) = s.opts.iter().find(|o| o.def.key == entry.key) {
                if super::super::parse(opt.def, entry.value).is_none() {
                    return Err(format!("Invalid {}", entry.key));
                }
            }
        }
        Ok(file)
    })();
    match result {
        Ok(file) => {
            for (i, opt) in s.opts.iter().enumerate() {
                let value = file
                    .entries()
                    .find(|entry| entry.key == opt.def.key)
                    .and_then(|entry| super::super::parse(opt.def, entry.value));
                if opt.env.is_none() {
                    if let Some(value) = value {
                        s.menu.center.pending.insert(i, value);
                    }
                }
            }
            s.file = file;
            s.menu.note =
                Some("Configuration reloaded into draft. Apply to update runtime.".into());
        }
        Err(e) => s.menu.note = Some(format!("Reload unchanged: {e}")),
    }
}

static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Routed from the existing game window procedure before title mouse handling.
/// The companion window never owns focus or accepts input itself.
pub(super) fn pointer_message(
    hwnd: *mut std::ffi::c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::*};
    window::event(hwnd, message);
    if !OPEN.load(std::sync::atomic::Ordering::Acquire) {
        return None;
    }
    if message == WM_KILLFOCUS {
        if let Some(s) = super::super::state().as_mut() {
            s.menu.repeat = None;
            s.menu.center.previous_keys.clear();
            s.menu.center.focus_wait = true;
            s.menu.center.pointer_down = false;
        }
        return None;
    }
    if message == WM_SETCURSOR {
        unsafe {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture};
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW));
        }
        return Some(1);
    }
    let button = matches!(
        message,
        WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_RBUTTONDOWN
            | WM_RBUTTONUP
            | WM_MBUTTONDOWN
            | WM_MBUTTONUP
            | WM_XBUTTONDOWN
            | WM_XBUTTONUP
            | WM_MOUSEWHEEL
            | WM_MOUSEHWHEEL
            | WM_MOUSEMOVE
    );
    if !button {
        return None;
    }
    let mut guard = super::super::state();
    let s = guard.as_mut()?;
    if s.menu.rebind.is_some() {
        return None;
    }
    if message == WM_LBUTTONUP {
        s.menu.center.pointer_down = false;
        window::pointer(None, false);
        return Some(0);
    }
    if message == WM_LBUTTONDOWN {
        if s.menu.center.pointer_down {
            return Some(0);
        }
        s.menu.center.pointer_down = true;
    }
    if message == WM_MOUSEWHEEL {
        let delta = ((wparam >> 16) as u16 as i16) as i32;
        act_on(s, if delta > 0 { UP } else { DOWN });
        super::show(s);
        return Some(0);
    }
    if !matches!(message, WM_LBUTTONDOWN | WM_MOUSEMOVE) {
        return Some(0);
    }
    let mut rect = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    let x = lparam as u16 as i16 as i32;
    let y = (lparam >> 16) as u16 as i16 as i32 - window::input_offset();
    let v = view(s);
    window::pointer(
        layout::point(rect.right, rect.bottom, x, y),
        s.menu.center.pointer_down,
    );
    if message == WM_MOUSEMOVE && !s.menu.center.pointer_down {
        return Some(0);
    }
    let positions = appearance::visible_rows(&v);
    let choice_count = v.choosing.map(|edit| {
        v.options
            .len()
            .saturating_sub(edit.saturating_sub(10))
            .min(11)
    });
    let hit = layout::hit(
        rect.right,
        rect.bottom,
        x,
        y,
        &positions,
        v.tabs.len(),
        choice_count,
    );
    if let Some(hit) = hit {
        if s.menu.center.ask_discard {
            if matches!(hit, layout::Hit::Close | layout::Hit::Cancel) {
                s.menu.center.ask_discard = false;
            }
            super::show(s);
            return Some(0);
        }
        if message == WM_MOUSEMOVE && !matches!(hit, layout::Hit::Slider(..)) {
            return Some(0);
        }
        match hit {
            layout::Hit::Domain(i) => {
                s.menu.center.domain = i;
                s.menu.center.tab = 0;
                s.menu.center.row = 0;
                s.menu.center.edit = None;
            }
            layout::Hit::Tab(i) => {
                s.menu.center.tab = i.min(tabs(s.menu.center.domain).len() - 1);
                s.menu.center.row = 0;
                s.menu.center.edit = None;
            }
            layout::Hit::Apply => apply(s),
            layout::Hit::Cancel => {
                s.menu.center.pending.clear();
                s.menu.note = Some("Pending graphics discarded.".into());
            }
            layout::Hit::Close => {
                if can_close(s) {
                    super::close(s);
                }
            }
            layout::Hit::Choice(i) => {
                let offset = v.choosing.unwrap_or(0).saturating_sub(10);
                if s.menu.center.domain == 3 {
                    s.menu.edit = Some(i + offset);
                } else {
                    s.menu.center.edit = Some(i + offset);
                }
                act_on(s, CONFIRM);
            }
            layout::Hit::Slider(row, fraction) => {
                if let Some(Line::Row {
                    control: Control::Slider { steps, .. },
                    ..
                }) = v.lines.get(row)
                {
                    let choice = ((fraction as f32 / 65535.0) * steps.saturating_sub(1) as f32)
                        .round() as usize;
                    if let Some(Item::Option(i)) = filtered(s).get(row).copied() {
                        s.menu.center.row = row;
                        set_pending(s, i, if choice == 0 { None } else { Some(choice - 1) });
                    }
                } else if message == WM_LBUTTONDOWN {
                    s.menu.center.row = row;
                    act_on(s, CONFIRM);
                }
            }
            layout::Hit::Row(i) | layout::Hit::Previous(i) | layout::Hit::Next(i) => {
                let control = s.menu.center.domain == 3;
                if control {
                    s.menu.cursor[super::CONTROLS_PAGE] = i;
                } else {
                    s.menu.center.row = i;
                }
                act_on(
                    s,
                    match hit {
                        layout::Hit::Previous(_) => LEFT,
                        layout::Hit::Next(_) => RIGHT,
                        _ => CONFIRM,
                    },
                );
            }
        }
        if s.menu.open {
            super::show(s);
        }
    }
    Some(0)
}

pub(super) fn act_on(s: &mut State, act: u32) {
    if s.menu.center.ask_discard {
        if act & CONFIRM != 0 {
            s.menu.center.pending.clear();
            super::close(s);
        } else if act & BACK != 0 {
            s.menu.center.ask_discard = false;
        }
        return;
    }
    if s.menu.center.searching && act & (CONFIRM | BACK) != 0 {
        s.menu.center.searching = false;
        return;
    }
    if act & (PREV_PAGE | NEXT_PAGE) != 0 {
        let n = tabs(s.menu.center.domain).len();
        s.menu.center.tab = (s.menu.center.tab + if act & PREV_PAGE != 0 { n - 1 } else { 1 }) % n;
        s.menu.center.row = 0;
        s.menu.center.edit = None;
        return;
    }
    if s.menu.center.domain == 3 {
        s.menu.page = super::CONTROLS_PAGE;
        super::act_on_controls(s, act);
        s.menu.page = super::CONTROLS_PAGE;
        return;
    }
    let rows = filtered(s);
    let len = rows.len();
    if len == 0 {
        if act & BACK != 0 && can_close(s) {
            super::close(s);
        }
        return;
    }
    let at = s.menu.center.row.min(len - 1);
    let item = rows[at];
    if let (Some(edit), Item::Option(i)) = (s.menu.center.edit, item) {
        let n = s.opts[i].def.choices.len() + 1;
        if act & (UP | LEFT) != 0 {
            s.menu.center.edit = Some(super::step_choice(s.opts[i].def, edit, n - 1, n));
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.center.edit = Some(super::step_choice(s.opts[i].def, edit, 1, n));
        } else if act & CONFIRM != 0 {
            s.menu.center.edit = None;
            set_pending(s, i, super::pick(edit));
        } else if act & BACK != 0 {
            s.menu.center.edit = None;
        }
        return;
    }
    if act & UP != 0 {
        s.menu.center.row = (at + len - 1) % len;
    } else if act & DOWN != 0 {
        s.menu.center.row = (at + 1) % len;
    } else if act & (LEFT | RIGHT) != 0 {
        if let Item::Option(i) = item {
            let n = s.opts[i].def.choices.len() + 1;
            let from = super::index(selected(s, i));
            let to = super::step_choice(
                s.opts[i].def,
                from,
                if act & LEFT != 0 { n - 1 } else { 1 },
                n,
            );
            set_pending(s, i, super::pick(to));
        }
    } else if act & BACK != 0 {
        if can_close(s) {
            super::close(s);
        }
    } else if act & CONFIRM != 0 {
        match item {
            Item::Option(i) => {
                if s.opts[i].env.is_some() {
                    s.menu.note = Some("Fixed by launch environment".into());
                } else if let Some(from) = selected(s, i).filter(|_| {
                    s.opts[i].def.choices.len() == 2
                        && s.opts[i].def.choices.iter().any(|c| c.text == "on")
                        && s.opts[i].def.choices.iter().any(|c| c.text == "off")
                }) {
                    set_pending(s, i, Some(1 - from));
                } else {
                    s.menu.center.edit = Some(super::index(selected(s, i)));
                }
            }
            Item::Apply => apply(s),
            Item::Cancel => {
                s.menu.center.pending.clear();
                s.menu.note = Some("Pending graphics discarded.".into());
            }
            Item::Defaults => {
                for i in 0..s.opts.len() {
                    if !s.opts[i].def.at_launch() {
                        set_pending(s, i, None);
                    }
                }
            }
            Item::Quality => preset(s, 0),
            Item::Balanced => preset(s, 1),
            Item::Performance => preset(s, 2),
            Item::Slot => {
                s.menu.center.slot = (s.menu.center.slot + 1) % 6;
                s.menu.center.confirm_save = false;
            }
            Item::Save => profile(s, true),
            Item::Load => profile(s, false),
            Item::Reload => reload(s),
            Item::Read(_, _) => {}
        }
    }
}

fn label(s: &State, item: Item) -> String {
    match item {
        Item::Option(i) => s.opts[i].def.label.into(),
        Item::Apply => "Apply pending graphics".into(),
        Item::Cancel => "Cancel pending graphics".into(),
        Item::Reload => "Reload configuration".into(),
        Item::Defaults => "Stage graphics defaults".into(),
        Item::Quality => "Stage Quality preset".into(),
        Item::Balanced => "Stage Balanced preset".into(),
        Item::Performance => "Stage Performance preset".into(),
        Item::Slot => "Named profile".into(),
        Item::Save => "Save named profile".into(),
        Item::Load => "Load named profile".into(),
        Item::Read(k, _) => k.into(),
    }
}
fn filtered(s: &State) -> Vec<Item> {
    list(s)
        .into_iter()
        .filter(|item| {
            let q = &s.menu.center.query;
            q.is_empty()
                || label(s, *item).to_lowercase().contains(q)
                || matches!(item, Item::Apply | Item::Cancel)
        })
        .collect()
}

fn view(s: &State) -> View {
    let c = &s.menu.center;
    let list = filtered(s);
    let at = c.row.min(list.len().saturating_sub(1));
    let mut help_title = "ArgenLARP F10".to_owned();
    let mut help_text="Your existing interface over the VODKA engine. Home / End switches section; Q / E switches page.".to_owned();
    let mut options = Vec::new();
    let mut notes = Vec::new();
    let mut lines = Vec::new();
    if c.domain == 3 {
        for (i, r) in super::control_rows().into_iter().enumerate() {
            let (label, value, when, about) = super::control_row_view(r);
            if i == s.menu.cursor[super::CONTROLS_PAGE] {
                help_title = label.into();
                help_text = about.into();
                notes.push(format!(
                    "Native VODKA Controls: {when}; persists in bindings.ini."
                ));
                let count = super::control_choice_count(r);
                options = (0..count)
                    .map(|n| {
                        (
                            super::control_choice_text(r, n),
                            n == super::control_current_idx(r),
                        )
                    })
                    .collect();
                if s.menu.rebind.is_some() {
                    notes.push("Press a key or mouse button to bind; Escape cancels.".into());
                }
            }
            lines.push(Line::Row {
                label: label.into(),
                value,
                values: Vec::new(),
                control: Control::Choice,
                dim: false,
                pending: false,
            });
        }
    } else {
        for (row, item) in list.iter().enumerate() {
            let label = label(s, *item);
            let (value, values, control, dim, pending) = match *item {
                Item::Option(i) => {
                    let opt = &s.opts[i];
                    let to = selected(s, i);
                    let values = std::iter::once(opt.text(None))
                        .chain((0..opt.def.choices.len()).map(|i| opt.text(Some(i))))
                        .collect::<Vec<_>>();
                    if row == at {
                        help_title = label.clone();
                        help_text = opt.def.about.into();
                        options = values
                            .iter()
                            .enumerate()
                            .map(|(n, v)| (v.clone(), n == super::index(to)))
                            .collect();
                        notes.push(super::file::when(opt.when(s.live)));
                        notes.push(format!(
                            "Saved: {} | Running: {}",
                            opt.text(opt.wanted),
                            opt.text(opt.running)
                        ));
                        if opt.def.page == Page::Untested {
                            notes.push("Experimental: no host visual verification claimed.".into());
                        }
                        if let Some((value, _)) = &opt.env {
                            notes.push(format!(
                                "Fixed by {}={value}",
                                opt.def.env.unwrap_or("launch")
                            ));
                        }
                    }
                    (
                        opt.text(to),
                        values,
                        if opt.env.is_some() {
                            Control::ReadOnly
                        } else if opt.def.choices.len() == 2
                            && opt.def.choices.iter().any(|c| c.text == "on")
                            && opt.def.choices.iter().any(|c| c.text == "off")
                            && to.is_some()
                        {
                            Control::Switch(opt.def.choices[to.unwrap()].text == "on")
                        } else if [
                            "gamma",
                            "upscaler_sharpening",
                            "draw_scale",
                            "crowd_density",
                            "traffic_density",
                            "motion_blur_scale",
                            "motion_blur_limit",
                        ]
                        .contains(&opt.def.key)
                        {
                            Control::Slider {
                                position: super::index(to),
                                steps: opt.def.choices.len() + 1,
                            }
                        } else {
                            Control::Choice
                        },
                        opt.env.is_some(),
                        c.pending.contains_key(&i),
                    )
                }
                Item::Read(_, value) => (value.into(), Vec::new(), Control::ReadOnly, true, false),
                Item::Slot => (
                    PROFILES[c.slot].into(),
                    Vec::new(),
                    Control::Choice,
                    false,
                    false,
                ),
                _ => (
                    if matches!(item, Item::Apply) {
                        format!("{} pending", c.pending.len())
                    } else {
                        "Enter".into()
                    },
                    Vec::new(),
                    Control::Action,
                    false,
                    false,
                ),
            };
            lines.push(Line::Row {
                label,
                value,
                values,
                control,
                dim,
                pending,
            });
        }
    }
    View {
        chinese: false,
        title: "ARGENLARP".into(),
        tabs: tabs(c.domain).iter().map(|s| s.to_uppercase()).collect(),
        tab: c.tab,
        lines,
        picked: if c.domain == 3 {
            s.menu.cursor[super::CONTROLS_PAGE]
        } else {
            at
        },
        help_title,
        help_text,
        options,
        choosing: if c.domain == 3 { s.menu.edit } else { c.edit },
        notes,
        foot_note: s
            .menu
            .note
            .clone()
            .or_else(|| Some("Home/End sections · Q/E pages · Enter select · Esc back".into())),
        pad: false,
        ask_reset: false,
        domains: DOMAINS.iter().map(|v| v.to_string()).collect(),
        domain: c.domain,
        query: if c.query.is_empty() {
            "/ Search".into()
        } else {
            c.query.clone()
        },
        graph: Vec::new(),
        modal: if c.ask_discard {
            Some((
                "Discard pending graphics?".into(),
                "Enter discards and closes. Escape returns to your pending edits.".into(),
            ))
        } else {
            None
        },
        detail: c.detail,
        see: 20,
        text: 1.0,
        status: if c.pending.is_empty() {
            "ALL CHANGES SAVED".into()
        } else {
            format!("{} UNSAVED", c.pending.len())
        },
        words: Words {
            options: "Options".into(),
            buttons: [
                ("APPLY".into(), 'Y'),
                ("CANCEL".into(), 'X'),
                ("TAB".into(), 'T'),
                ("SELECT".into(), 'A'),
                ("BACK".into(), 'B'),
            ],
            reset_title: "RESET?".into(),
            reset_text: "Stage defaults; Apply commits them.".into(),
            yes: "YES".into(),
            no: "NO".into(),
        },
    }
}

pub(super) fn show(s: &State) -> bool {
    let v = view(s);
    let mut painter = s.menu.center.painter.borrow_mut();
    if let Some(painter) = painter.as_ref() {
        painter.publish(v);
    } else {
        *painter = Some(window::Painter::start(v));
        println!("ARGENLARP_F10 opened: original ArgenLARP painter, VODKA input/settings");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state(path: std::path::PathBuf) -> State {
        let def = larp_game::settings::SETTINGS
            .iter()
            .find(|d| d.target.in_block() && !d.at_launch() && d.choices.len() > 1)
            .unwrap();
        State {
            path,
            file: super::super::super::file::File::parse("; preserved\n[picture]\n"),
            opts: vec![super::super::super::Opt {
                def,
                wanted: None,
                running: None,
                queued: None,
                title: None,
                env: None,
            }],
            menu: super::super::Menu::default(),
            manager: None,
            live: false,
            applied: false,
        }
    }
    #[test]
    fn open_cancel_and_apply_are_separate_transactions() {
        let dir =
            std::env::temp_dir().join(format!("argenlarp-f10-transaction-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, "; original\n").unwrap();
        let mut s = state(path.clone());
        opened(&mut s);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "; original\n");
        set_pending(&mut s, 0, Some(0));
        assert_eq!(s.opts[0].wanted, None);
        assert!(!can_close(&mut s));
        s.menu.center.pending.clear();
        s.menu.center.ask_discard = false;
        assert!(can_close(&mut s));
        set_pending(&mut s, 0, Some(1));
        apply(&mut s);
        assert_eq!(s.opts[0].wanted, Some(1));
        assert!(s.menu.center.pending.is_empty());
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains(s.opts[0].def.choices[1].text)
        );
        close(&mut s);
        assert!(!OPEN.load(std::sync::atomic::Ordering::Acquire));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn failed_save_keeps_draft_and_running_value() {
        let mut s = state(std::path::PathBuf::from(
            "Z:/unavailable-argenlarp-ui/settings.ini",
        ));
        set_pending(&mut s, 0, Some(0));
        apply(&mut s);
        assert_eq!(s.opts[0].wanted, None);
        assert_eq!(s.opts[0].running, None);
        assert_eq!(s.menu.center.pending.get(&0), Some(&Some(0)));
    }
    pub(super) fn sample_view() -> View {
        view(&state(
            std::env::temp_dir().join("argenlarp-ui-window-fixture.ini"),
        ))
    }
    #[test]
    fn long_settings_list_renders_vertical_scrollbar_at_all_output_shapes() {
        let mut v = sample_view();
        let source = v.lines.clone();
        for _ in 0..12 {
            v.lines.extend(source.iter().cloned());
        }
        v.picked = v.lines.len() - 1;
        for (w, h) in [
            (640, 360),
            (1264, 681),
            (1920, 1080),
            (2560, 1080),
            (1024, 768),
        ] {
            let (pw, ph, pixels) = appearance::paint(&v, w, h).expect("long native list renders");
            assert_eq!((pw, ph), (w, h));
            assert_eq!(pixels.len(), (w * h) as usize);
        }
    }
    #[test]
    fn rapid_selection_and_focus_recovery_preserve_the_draft() {
        let mut s = state(std::env::temp_dir().join("argenlarp-ui-selection-fixture.ini"));
        s.menu.center.domain = 5;
        s.menu.center.focus_wait = true;
        assert!(raw_input(&mut s, &[0x74]));
        assert!(s.menu.center.pending.is_empty());
        assert!(raw_input(&mut s, &[]));
        for i in 0..1000 {
            let to = Some(i % s.opts[0].def.choices.len());
            set_pending(&mut s, 0, to);
            assert_eq!(selected(&s, 0), to);
            assert_eq!(s.opts[0].wanted, None);
        }
        assert!(raw_input(&mut s, &[0x75]));
        assert!(s.menu.center.pending.is_empty());
        assert_eq!(s.opts[0].running, None);
    }
}
