//! One navigation owner for the runtime shell. F10 remains its Graphics entry.

use super::{State, display, menu, transaction};

pub const PREV_DOMAIN: u32 = 0x1000;
pub const NEXT_DOMAIN: u32 = 0x2000;
pub const SEARCH: u32 = 0x4000;
pub const DETAIL_UP: u32 = 0x8000;
pub const DETAIL_DOWN: u32 = 0x10000;
pub const APPLY: u32 = 0x20000;
pub const CANCEL: u32 = 0x40000;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
#[repr(usize)]
pub(super) enum Domain {
    Home,
    #[default]
    Graphics,
    Developer,
    Controls,
    Interface,
    Experimental,
}

pub(super) const DOMAINS: [Domain; 6] = [
    Domain::Home,
    Domain::Graphics,
    Domain::Developer,
    Domain::Controls,
    Domain::Interface,
    Domain::Experimental,
];
pub(super) const NAMES: [&str; 6] = [
    "Overview",
    "Graphics",
    "Diagnostics",
    "Controls",
    "Interface",
    "Advanced",
];

#[derive(Default)]
pub(super) struct Center {
    pub domain: Domain,
    pub query: String,
    pub searching: bool,
    pub search_held: Vec<u8>,
    pub ask_discard: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Graphics,
    Developer,
    Controls,
    Apply,
    Cancel,
    Reload,
    Defaults,
    ProfileSlot,
    SaveProfile,
    LoadProfile,
    Quality,
    Balanced,
    Performance,
    RestoreLegacyPerformance,
    Refresh,
    ExportDiagnostics,
    LegacyBindings,
}

impl Action {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Graphics => "Open Graphics Center",
            Self::Developer => "Open Developer Suite",
            Self::Controls => "Open Controls",
            Self::Apply => "Apply pending graphics",
            Self::Cancel => "Cancel pending graphics",
            Self::Reload => "Reload configuration",
            Self::Defaults => "Stage graphics defaults",
            Self::ProfileSlot => "Named profile",
            Self::SaveProfile => "Save named profile",
            Self::LoadProfile => "Load named profile",
            Self::Quality => "Stage Quality preset",
            Self::Balanced => "Stage Balanced preset",
            Self::Performance => "Stage Performance preset",
            Self::RestoreLegacyPerformance => "Restore legacy Performance backup",
            Self::Refresh => "Refresh telemetry",
            Self::ExportDiagnostics => "Export diagnostic snapshot",
            Self::LegacyBindings => "Edit all key bindings",
        }
    }
    pub(super) fn about(self) -> &'static str {
        match self {
            Self::Apply => {
                "Save pending graphics changes and apply supported options. Settings marked Restart take effect on your next launch. Active values remain visible in each setting's details."
            }
            Self::Cancel => {
                "Discard pending graphics edits. Successfully applied settings remain saved."
            }
            Self::Reload => {
                "Read your latest saved configuration while keeping pending edits. If the same option changed elsewhere, reload before applying it. Settings marked Restart retain their current value until the next launch."
            }
            Self::Defaults => {
                "Stage defaults for supported graphics settings. Defaults use the title's own values or the layer's documented defaults. Apply to request changes."
            }
            Self::ProfileSlot => {
                "Choose Quality, Balanced, Performance, or one of three custom slots. Profiles store your graphics choices and keep unrelated settings intact."
            }
            Self::SaveProfile => {
                "Press twice to save your current graphics choices in the selected slot. This includes pending changes. Existing profile contents are replaced; your game saves are preserved."
            }
            Self::LoadProfile => {
                "Load the selected profile into pending changes. Apply saves and activates supported options; Cancel discards the loaded changes. Invalid or incompatible profiles leave your current edits intact."
            }
            Self::Quality | Self::Balanced | Self::Performance => {
                "Stages only internal upscaler resolution and streamed texture mip detail. Quality: quality/full. Balanced: balanced/one mip down. Performance: ultra-performance/two mips down. No measured FPS claim is made. Cancel restores unapplied edits."
            }
            Self::RestoreLegacyPerformance => {
                "Stage the two values saved by the previous F10 Performance preset. The legacy backup is preserved. Apply to restore them; Cancel discards the staged restoration."
            }
            Self::Refresh => {
                "Refresh the existing diagnostic providers on a worker. Missing or busy providers remain unavailable. Opening a page never initializes D3D12, creates PSOs or reads shader cache entries."
            }
            Self::ExportDiagnostics => {
                "Export the cached diagnostic pages to a new timestamped text file under argenlarp/diagnostics. Includes retained log messages; review personal paths before sharing."
            }
            Self::LegacyBindings => {
                "Open the existing complete live keyboard binding editor inside the same interface and input-capture lifecycle. Escape returns to Controls."
            }
            Self::Graphics => {
                "Configure real rendering settings, preview supported window modes, inspect provider state and manage graphics profiles."
            }
            Self::Developer => {
                "Inspect the initialized renderer, native frame history, shaders, pipelines, memory pools, storage scheduler and bounded diagnostic events."
            }
            Self::Controls => {
                "Configure existing mouse, keyboard, controller and camera options with their actual application policies."
            }
        }
    }
}

pub(super) fn open(s: &mut State, domain: Domain) {
    let pad = s.menu.look.pad;
    s.menu.center.domain = domain;
    s.menu.center.query.clear();
    s.menu.center.searching = false;
    s.menu.look = super::look::Place::default();
    s.menu.look.pad = pad;
    s.menu.editor.confirm_save = false;
}

pub(super) fn action(s: &mut State, action: Action) {
    match action {
        Action::Graphics => open(s, Domain::Graphics),
        Action::Developer => open(s, Domain::Developer),
        Action::Controls => open(s, Domain::Controls),
        Action::Apply => transaction::apply(s),
        Action::Cancel => transaction::cancel(s),
        Action::Reload => transaction::reload(s),
        Action::Defaults => transaction::defaults(s),
        Action::ProfileSlot => {
            s.menu.editor.slot = (s.menu.editor.slot + 1) % transaction::PROFILE_NAMES.len()
        }
        Action::SaveProfile => {
            if s.menu.editor.confirm_save {
                transaction::save_profile(s);
                s.menu.editor.confirm_save = false;
            } else {
                s.menu.editor.confirm_save = true;
                s.menu.note = Some("Press Save named profile again to confirm replacement.".into());
            }
        }
        Action::LoadProfile => transaction::load_profile(s),
        Action::Quality => transaction::preset(s, 0),
        Action::Balanced => transaction::preset(s, 1),
        Action::Performance => transaction::preset(s, 2),
        Action::RestoreLegacyPerformance => transaction::restore_legacy_preset(s),
        Action::Refresh => s.menu.inspector.refresh(),
        Action::ExportDiagnostics => {
            let text = s.menu.inspector.export();
            transaction::export(s, text);
        }
        Action::LegacyBindings => {
            s.menu.bindings = true;
        }
    }
    if action != Action::SaveProfile {
        s.menu.editor.confirm_save = false;
    }
}

/// True when this input was taken by shell navigation, modal state or search.
pub(super) fn input(s: &mut State, act: u32, raw: &[u8]) -> bool {
    if s.menu.center.ask_discard {
        if act & menu::CONFIRM != 0 {
            transaction::cancel(s);
            s.menu.center.ask_discard = false;
            menu::close(s);
        } else if act & menu::BACK != 0 {
            s.menu.center.ask_discard = false;
        }
        return true;
    }
    if let Some(status) = display::status(s) {
        match status {
            display::Status::Confirm(_) if act & menu::CONFIRM != 0 => display::choose(s, true),
            _ if act & (menu::BACK | menu::TOGGLE) != 0 => display::choose(s, false),
            _ => {}
        }
        return true;
    }
    if transaction::busy(s) {
        return true;
    }
    if super::look::reset_input(s, act) {
        return true;
    }
    if s.menu.bindings {
        return false;
    }
    if act & SEARCH != 0 {
        s.menu.center.searching = !s.menu.center.searching;
        s.menu.center.search_held = raw.to_vec();
        return true;
    }
    if s.menu.center.searching {
        let center = &mut s.menu.center;
        let mut changed = false;
        if act & menu::BACK != 0 {
            center.searching = false;
            center.query.clear();
            changed = true;
        } else if act & menu::CONFIRM != 0 {
            center.searching = false;
            changed = true;
        } else {
            for &vk in raw.iter().filter(|vk| !center.search_held.contains(vk)) {
                match vk {
                    0x08 => {
                        changed |= center.query.pop().is_some();
                    }
                    0x41..=0x5A | 0x30..=0x39 if center.query.len() < 48 => {
                        center.query.push((vk as char).to_ascii_lowercase());
                        changed = true;
                    }
                    0x20 if center.query.len() < 48 => {
                        center.query.push(' ');
                        changed = true;
                    }
                    0xBD if center.query.len() < 48 => {
                        center.query.push('-');
                        changed = true;
                    }
                    _ => {}
                }
            }
        }
        center.search_held = raw.to_vec();
        return changed;
    }
    if act & (PREV_DOMAIN | NEXT_DOMAIN) != 0 {
        let at = s.menu.center.domain as usize;
        let next = if act & PREV_DOMAIN != 0 {
            (at + DOMAINS.len() - 1) % DOMAINS.len()
        } else {
            (at + 1) % DOMAINS.len()
        };
        open(s, DOMAINS[next]);
        return true;
    }
    if act & APPLY != 0 {
        transaction::apply(s);
        return true;
    }
    if act & CANCEL != 0 {
        transaction::cancel(s);
        return true;
    }
    if act & (DETAIL_UP | DETAIL_DOWN) != 0 {
        super::look::scroll_detail(s, act & DETAIL_DOWN != 0);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_has_one_graphics_domain_and_no_empty_spawn_destination() {
        assert_eq!(DOMAINS.len(), NAMES.len());
        assert_eq!(
            DOMAINS.iter().filter(|&&d| d == Domain::Graphics).count(),
            1
        );
        assert_eq!(Domain::default(), Domain::Graphics);
    }

    #[test]
    fn search_is_bounded_edge_driven_and_does_not_activate_actions() {
        let mut s = super::super::test_state(Default::default());
        assert!(input(&mut s, SEARCH, &[0xBF]));
        assert!(input(&mut s, menu::RESET_ALL, b"F"));
        assert_eq!(s.menu.center.query, "f");
        assert!(!input(&mut s, 0, b"F"));
        for _ in 0..60 {
            input(&mut s, 0, &[]);
            input(&mut s, 0, b"A");
        }
        assert_eq!(s.menu.center.query.len(), 48);
        input(&mut s, menu::CONFIRM, &[0x0D]);
        assert!(!s.menu.center.searching);
        input(&mut s, NEXT_DOMAIN, &[]);
        assert_eq!(s.menu.center.domain, Domain::Developer);
        assert!(s.menu.center.query.is_empty());
    }
}
