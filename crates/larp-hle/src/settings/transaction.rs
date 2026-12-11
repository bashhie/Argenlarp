//! Staged graphics edits and versioned named profiles. Disk work runs on a
//! single bounded job; runtime requests publish only after a successful save.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use larp_game::settings::{Setting, Target};

use super::{Pick, State, file, menu, parse};

pub(super) const PROFILE_NAMES: [&str; 6] = [
    "Quality",
    "Balanced",
    "Performance",
    "Custom 1",
    "Custom 2",
    "Custom 3",
];
const PROFILE_FILES: [&str; 6] = [
    "quality.ini",
    "balanced.ini",
    "performance.ini",
    "custom-1.ini",
    "custom-2.ini",
    "custom-3.ini",
];
const MAX_PROFILE: u64 = 64 * 1024;

#[derive(Default)]
pub(super) struct Editor {
    pending: BTreeMap<usize, Pick>,
    job: Option<Receiver<Result<Completed, String>>>,
    pub(super) slot: usize,
    pub(super) confirm_save: bool,
}

enum Completed {
    Reloaded(file::File),
    Applied {
        file: file::File,
        picks: Vec<(usize, Pick)>,
    },
    Loaded(Vec<(usize, Pick)>),
    Saved,
    Exported(PathBuf),
}

pub(super) fn graphics(def: &Setting) -> bool {
    !matches!(
        def.target,
        Target::Language | Target::FirstPerson | Target::HudPlacement | Target::HudScale
    )
}

pub(super) fn selected(s: &State, index: usize) -> Pick {
    s.menu
        .editor
        .pending
        .get(&index)
        .copied()
        .unwrap_or(s.opts[index].wanted)
}

pub(super) fn count(s: &State) -> usize {
    s.menu.editor.pending.len()
}
pub(super) fn busy(s: &State) -> bool {
    s.menu.editor.job.is_some()
}

/// Describe the requested pair without claiming the renderer has applied it.
pub(super) fn profile_name(s: &State) -> &'static str {
    let value = |key| {
        s.opts
            .iter()
            .enumerate()
            .find(|(_, o)| o.def.key == key)
            .and_then(|(i, o)| selected(s, i).map(|p| o.def.choices[p].text))
    };
    match (value("upscaler_mode"), value("texture_detail")) {
        (Some("quality"), Some("full")) => "Quality request",
        (Some("balanced"), Some("1 level down")) => "Balanced request",
        (Some("ultra performance"), Some("2 levels down")) => "Performance request",
        _ => "Custom request",
    }
}

pub(super) fn stage(s: &mut State, index: usize, pick: Pick) {
    if busy(s) {
        return;
    }
    let Some(opt) = s.opts.get(index) else {
        s.menu.note = Some("Invalid setting identifier.".into());
        return;
    };
    if !graphics(opt.def) {
        menu::change(s, index, pick);
        return;
    }
    if s.opts[index].env.is_some() {
        s.menu.note = Some("This value is fixed by the launch environment.".into());
        return;
    }
    if pick.is_some_and(|i| i >= s.opts[index].def.choices.len()) {
        s.menu.note = Some("Unsupported value; no setting was changed.".into());
        return;
    }
    if let Some(reason) = s.opts[index].def.unavailable_reason() {
        s.menu.note = Some(reason.into());
        return;
    }
    if let Err(error) = supported(s, index, pick) {
        s.menu.note = Some(error);
        return;
    }
    if pick == s.opts[index].wanted {
        s.menu.editor.pending.remove(&index);
    } else {
        s.menu.editor.pending.insert(index, pick);
    }
}

pub(super) fn cancel(s: &mut State) {
    if !busy(s) {
        s.menu.editor.pending.clear();
        s.menu.note = Some("Pending graphics edits discarded.".into());
    }
}

pub(super) fn defaults(s: &mut State) {
    let picks: Vec<_> = s
        .opts
        .iter()
        .enumerate()
        .filter(|(_, o)| profile_setting(o.def) && o.env.is_none())
        .map(|(i, _)| (i, None))
        .collect();
    stage_batch(s, &picks);
}

/// Presets and resets must either stage every requested field or retain all
/// prior edits. Validate against the complete proposal, independent of key order.
pub(super) fn stage_batch(s: &mut State, picks: &[(usize, Pick)]) -> bool {
    if busy(s) {
        return false;
    }
    let mut proposed = s.menu.editor.pending.clone();
    proposed.extend(picks.iter().copied());
    for &(i, pick) in picks {
        let result = s
            .opts
            .get(i)
            .ok_or_else(|| "Unknown setting".to_owned())
            .and_then(|o| {
                if o.env.is_some() {
                    return Err(format!("{} is fixed by the launch environment", o.def.key));
                }
                if !graphics(o.def) {
                    return Err("Only graphics settings can be staged together".into());
                }
                supported_with(s, i, pick, &proposed)
            });
        if let Err(error) = result {
            s.menu.note = Some(error);
            return false;
        }
    }
    s.menu.editor.pending = proposed
        .into_iter()
        .filter(|(i, p)| s.opts[*i].wanted != *p)
        .collect();
    true
}

fn profile_setting(def: &Setting) -> bool {
    graphics(def) && def.unavailable_reason().is_none()
}

/// Validates the complete proposed configuration, including dependent fields.
pub(super) fn supported(s: &State, index: usize, pick: Pick) -> Result<(), String> {
    supported_with(s, index, pick, &s.menu.editor.pending)
}

fn supported_with(
    s: &State,
    index: usize,
    pick: Pick,
    proposed_picks: &BTreeMap<usize, Pick>,
) -> Result<(), String> {
    let opt = s.opts.get(index).ok_or("Unknown setting")?;
    if pick.is_some_and(|p| p >= opt.def.choices.len()) {
        return Err("Unsupported value".into());
    }
    if let Some(reason) = opt.def.unavailable_reason() {
        return Err(reason.into());
    }
    let proposed = |key: &str| {
        s.opts
            .iter()
            .enumerate()
            .find(|(_, o)| o.def.key == key)
            .and_then(|(i, o)| {
                o.env.as_ref().map(|v| v.1).or_else(|| {
                    let p = if i == index {
                        pick
                    } else {
                        proposed_picks.get(&i).copied().unwrap_or(o.wanted)
                    };
                    p.map(|p| o.def.choices[p].value)
                })
            })
    };
    if matches!(
        opt.def.target,
        Target::Upscaler | Target::FrameGenerator | Target::FrameGeneration
    ) {
        larp_game::settings::validate_combination(proposed).map_err(str::to_owned)?;
        if proposed("frame_generation").is_some_and(|count| count > 0.0) {
            let most =
                larp_gpu::dlssfg::available_limit(proposed("frame_generator").map(|v| v as u32))?;
            if proposed("frame_generation").unwrap_or(0.0) > f64::from(most) {
                return Err(format!(
                    "Provider supports at most {}x generation.",
                    most + 1
                ));
            }
        }
    }
    let Some(pick) = pick else {
        return Ok(());
    };
    let value = opt.def.choices[pick].value;
    match opt.def.target {
        Target::CrowdDensity if !crate::population::available(false) => {
            Err(crate::population::status(false))
        }
        Target::TrafficDensity if !crate::population::available(true) => {
            Err(crate::population::status(true))
        }
        Target::Reflex | Target::NvapiCvv
            if value != 0.0 && larp_gpu::inspection::nvidia() == Some(false) =>
        {
            Err("This option requires an NVIDIA adapter.".into())
        }
        Target::Upscaler => larp_gpu::dlss::availability(value as u32),
        Target::UpscalerScale | Target::Sharpening if proposed("upscaler") == Some(0.0) => {
            Err("Select a layer upscaler before changing this value.".into())
        }
        Target::FrameGenerator => larp_gpu::dlssfg::available_limit(Some(value as u32)).map(|_| ()),
        _ => Ok(()),
    }
}

pub(super) fn reload(s: &mut State) {
    if busy(s) {
        return;
    }
    let path = s.path.clone();
    job(s, move || {
        let file = super::persistence::read(&path)
            .map_err(|e| format!("Configuration was not reloaded: {e}"))?;
        super::persistence::validate(&file)?;
        Ok(Completed::Reloaded(file))
    });
}

/// A preset is a concrete pair of settings, staged like manual edits.
pub(super) fn preset(s: &mut State, profile: usize) {
    let pair = match profile {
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
    let planned: Result<Vec<_>, String> = pair
        .into_iter()
        .map(|(key, value)| {
            let i = s
                .opts
                .iter()
                .position(|o| o.def.key == key)
                .ok_or_else(|| format!("Preset unavailable: {key} is missing"))?;
            if s.opts[i].env.is_some() {
                return Err(format!(
                    "Preset unavailable: {key} is fixed by the launch environment"
                ));
            }
            let pick = parse(s.opts[i].def, value)
                .ok_or_else(|| format!("Preset unavailable: {value} is unsupported"))?;
            Ok((i, pick))
        })
        .collect();
    let planned = match planned {
        Ok(planned) => planned,
        Err(error) => {
            s.menu.note = Some(error);
            return;
        }
    };
    if stage_batch(s, &planned) {
        s.menu.note = Some(
            "Preset staged: internal resolution and streamed mip detail only. Apply to request it."
                .into(),
        );
    }
}

fn job(s: &mut State, work: impl FnOnce() -> Result<Completed, String> + Send + 'static) {
    if busy(s) {
        return;
    }
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    match std::thread::Builder::new()
        .name("argenlarp-settings".into())
        .spawn(move || {
            let _ = send.send(work());
        }) {
        Ok(_) => {
            s.menu.editor.job = Some(receive);
            s.menu.note = Some("Working…".into());
        }
        Err(error) => s.menu.note = Some(format!("Could not start settings job: {error}")),
    }
}

pub(super) fn restore_legacy_preset(s: &mut State) {
    if !super::extra::performance_backup_available(s) {
        s.menu.note = Some("No legacy Performance backup is available.".into());
        return;
    }
    let planned: Result<Vec<_>, String> = ["upscaler_mode", "texture_detail"]
        .into_iter()
        .map(|key| {
            let i = s
                .opts
                .iter()
                .position(|o| o.def.key == key)
                .ok_or("Missing legacy setting")?;
            if s.opts[i].env.is_some() {
                return Err(format!("{key} is fixed by the launch environment"));
            }
            let value = menu::value(s, &format!("performance_preset_backup_{key}"))
                .ok_or("Incomplete legacy backup")?;
            Ok((
                i,
                parse(s.opts[i].def, &value).ok_or("Invalid legacy backup value")?,
            ))
        })
        .collect();
    match planned {
        Ok(picks) => {
            if stage_batch(s, &picks) {
                s.menu.note =
                    Some("Legacy Performance backup staged. Apply to restore its values.".into());
            }
        }
        Err(error) => s.menu.note = Some(error),
    }
}

fn validated(s: &State) -> Result<Vec<(usize, Pick)>, String> {
    larp_game::settings::validate_combination(|key| {
        let (i, o) = s.opts.iter().enumerate().find(|(_, o)| o.def.key == key)?;
        o.env
            .as_ref()
            .map(|v| v.1)
            .or_else(|| selected(s, i).map(|p| o.def.choices[p].value))
    })
    .map_err(str::to_owned)?;
    s.menu
        .editor
        .pending
        .iter()
        .map(|(&index, &pick)| {
            let opt = s.opts.get(index).ok_or("Setting no longer exists")?;
            if opt.env.is_some() {
                return Err(format!(
                    "{} is fixed by the launch environment",
                    opt.def.key
                ));
            }
            if !graphics(opt.def) || pick.is_some_and(|i| i >= opt.def.choices.len()) {
                return Err(format!("Invalid value of {}", opt.def.key));
            }
            supported(s, index, pick)?;
            Ok((index, pick))
        })
        .collect()
}

pub(super) fn apply(s: &mut State) {
    if busy(s) {
        return;
    }
    let picks = match validated(s) {
        Ok(picks) if !picks.is_empty() => picks,
        Ok(_) => {
            s.menu.note = Some("No pending graphics edits.".into());
            return;
        }
        Err(error) => {
            s.menu.note = Some(error);
            return;
        }
    };
    let before = file::File::parse(&s.file.text());
    let path = s.path.clone();
    job(s, move || {
        let file = super::persistence::commit(&path, &before, &picks)?;
        Ok(Completed::Applied { file, picks })
    });
}

pub(super) fn poll(s: &mut State) -> bool {
    let Some(receive) = &s.menu.editor.job else {
        return false;
    };
    let result = match receive.try_recv() {
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => {
            Err("Settings worker ended without a result. No runtime request was published.".into())
        }
        Ok(result) => result,
    };
    s.menu.editor.job = None;
    finish(s, result);
    true
}

/// Shutdown only: give the one accepted settings transaction a bounded chance
/// to finish. Input polling never waits for disk I/O.
pub(super) fn drain(s: &mut State, timeout: std::time::Duration) -> Result<(), String> {
    let Some(receive) = s.menu.editor.job.as_ref() else {
        return Ok(());
    };
    let result = receive
        .recv_timeout(timeout)
        .map_err(|e| format!("Settings shutdown did not complete: {e}"))?;
    s.menu.editor.job = None;
    let outcome = result.as_ref().map(|_| ()).map_err(Clone::clone);
    finish(s, result);
    outcome
}

fn finish(s: &mut State, result: Result<Completed, String>) {
    s.menu.note = Some(match result {
        Err(error) => error,
        Ok(Completed::Reloaded(file)) => {
            super::persistence::publish_reload(s, file);
            "Configuration reloaded. Pending edits retained; restart-only values remain marked."
                .into()
        }
        Ok(Completed::Applied { file, picks }) => {
            let count = picks.len();
            let restart = picks.iter().any(|&(i, _)| {
                matches!(s.opts[i].when(s.live), larp_game::settings::When::Start(_))
            });
            super::persistence::publish_reload(s, file);
            s.menu.editor.pending.clear();
            format!(
                "Saved {count} settings; runtime changes requested.{} Check Runtime state for active providers.",
                if restart {
                    " Some require restart."
                } else {
                    ""
                }
            )
        }
        Ok(Completed::Loaded(picks)) => {
            let proposed: BTreeMap<_, _> = picks.into_iter().collect();
            let result = proposed.iter().try_for_each(|(&i, &pick)| {
                if s.opts[i].env.is_some() {
                    if s.opts[i].wanted == pick {
                        return Ok(());
                    }
                    return Err(format!(
                        "{} is fixed by the launch environment",
                        s.opts[i].def.key
                    ));
                }
                supported_with(s, i, pick, &proposed)
            });
            if let Err(error) = result {
                format!("Profile not loaded: {error}. Pending edits retained.")
            } else {
                s.menu.editor.pending = proposed
                    .into_iter()
                    .filter(|(i, p)| s.opts[*i].wanted != *p)
                    .collect();
                format!(
                    "Profile loaded: {} pending edits. Apply to request changes.",
                    count(s)
                )
            }
        }
        Ok(Completed::Saved) => "Named graphics profile saved.".into(),
        Ok(Completed::Exported(path)) => {
            format!("Diagnostic snapshot exported to {}", path.display())
        }
    });
}

fn profile_path(s: &State) -> PathBuf {
    s.path
        .with_file_name("argenlarp")
        .join("profiles")
        .join(PROFILE_FILES[s.menu.editor.slot.min(PROFILE_FILES.len() - 1)])
}

fn render_profile(s: &State) -> String {
    let mut text = String::from(
        "; ARGENLARP graphics profile: requested settings, not active-state evidence.\n[argenlarp-graphics]\nversion = 1\n\n[settings]\n",
    );
    for (i, opt) in s
        .opts
        .iter()
        .enumerate()
        .filter(|(_, o)| profile_setting(o.def))
    {
        let pick = selected(s, i);
        text.push_str(&format!(
            "{} = {}\n",
            opt.def.key,
            pick.map_or("default", |p| opt.def.choices[p].text)
        ));
    }
    text
}

fn parse_profile(text: &str) -> Result<Vec<(usize, Pick)>, String> {
    if text.len() as u64 > MAX_PROFILE {
        return Err("Profile exceeds 64 KiB.".into());
    }
    let mut section = "";
    let mut version = None;
    let mut entries = BTreeMap::new();
    for raw in text.trim_start_matches('\u{FEFF}').lines() {
        let line = raw.split([';', '#']).next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if !matches!(header, "argenlarp-graphics" | "settings") {
                return Err(format!("Unknown profile section: {header}"));
            }
            section = header;
            continue;
        }
        let (key, value) = line.split_once('=').ok_or("Malformed profile entry")?;
        let (key, value) = (key.trim(), value.trim());
        if section == "argenlarp-graphics" && key == "version" {
            if version.replace(value).is_some() {
                return Err("Duplicate profile version".into());
            }
        } else if section == "settings" {
            let key = larp_game::settings::renamed_key(key).unwrap_or(key);
            let index = super::SETTINGS
                .iter()
                .position(|d| d.key == key && profile_setting(d))
                .ok_or_else(|| format!("Unsupported graphics profile setting: {key}"))?;
            let pick = parse(&super::SETTINGS[index], value)
                .ok_or_else(|| format!("Invalid value of {key}: {value}"))?;
            if entries.insert(index, pick).is_some() {
                return Err(format!("Duplicate profile setting: {key}"));
            }
        } else {
            return Err(format!("Unknown profile field: {key}"));
        }
    }
    if version != Some("1") {
        return Err("Unsupported or missing graphics profile version (expected 1).".into());
    }
    if entries.is_empty() {
        return Err("The profile contains no graphics settings.".into());
    }
    Ok(entries.into_iter().collect())
}

pub(super) fn save_profile(s: &mut State) {
    let path = profile_path(s);
    let text = render_profile(s);
    job(s, move || {
        larp_core::ensure_outside_repo(&path).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(path.parent().ok_or("No profile directory")?)
            .map_err(|e| e.to_string())?;
        super::save(&path, &text).map_err(|e| format!("Profile was not saved: {e}"))?;
        Ok(Completed::Saved)
    });
}

pub(super) fn load_profile(s: &mut State) {
    let path = profile_path(s);
    job(s, move || {
        let file = std::fs::File::open(path).map_err(|e| format!("Profile was not loaded: {e}"))?;
        let mut bytes = Vec::new();
        file.take(MAX_PROFILE + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let text = std::str::from_utf8(&bytes).map_err(|_| "Profiles must be UTF-8")?;
        Ok(Completed::Loaded(parse_profile(text)?))
    });
}

pub(super) fn export(s: &mut State, text: String) {
    let root = s.path.with_file_name("argenlarp").join("diagnostics");
    job(s, move || {
        larp_core::ensure_outside_repo(&root).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = root.join(format!("snapshot-{stamp}.txt"));
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        Ok(Completed::Exported(path))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(key: &str) -> usize {
        super::super::SETTINGS
            .iter()
            .position(|d| d.key == key)
            .unwrap()
    }

    #[test]
    fn dependency_validation_handles_reverse_edits_defaults_and_environment_overrides() {
        let mut s = sample(Default::default());
        let upscaler = index("upscaler");
        let generation = index("frame_generation");
        let off = parse(s.opts[upscaler].def, "off").unwrap();
        s.opts[generation].wanted = parse(s.opts[generation].def, "2x").unwrap();
        assert!(
            supported(&s, upscaler, off)
                .unwrap_err()
                .contains("requires a layer upscaler")
        );
        s.menu.editor.pending.insert(upscaler, off);
        assert!(
            validated(&s).is_err(),
            "Apply validates the complete proposal"
        );
        s.menu.editor.pending.clear();
        assert!(stage_batch(&mut s, &[(upscaler, off), (generation, None)]));
        assert!(
            validated(&s).is_ok(),
            "batch resets are independent of field order"
        );
        s.menu.editor.pending.clear();
        s.opts[upscaler].env = Some(("off".into(), 0.0));
        assert!(
            validated(&s).is_err(),
            "launch overrides participate in validation"
        );
    }

    #[test]
    fn unsupported_preset_never_leaves_partial_edits_or_overwrites_the_error() {
        let mut s = sample(Default::default());
        let gamma = index("gamma");
        stage(&mut s, gamma, Some(16));
        s.opts[index("upscaler")].wanted =
            parse(&super::super::SETTINGS[index("upscaler")], "off").unwrap();
        let before = s.menu.editor.pending.clone();
        preset(&mut s, 2);
        assert_eq!(s.menu.editor.pending, before);
        assert!(
            s.menu
                .note
                .as_deref()
                .unwrap()
                .contains("Select a layer upscaler")
        );
        let generation = index("frame_generation");
        s.opts[generation].env = Some(("2x".into(), 1.0));
        defaults(&mut s);
        assert_eq!(
            s.menu.editor.pending, before,
            "invalid batch defaults retain previous edits"
        );
    }

    #[test]
    fn shutdown_finishes_accepted_saves_and_timeout_retains_owned_work() {
        let dir = std::env::temp_dir().join(format!("argenlarp-shutdown-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = sample(dir.join("settings.ini"));
        let gamma = s.opts.iter().position(|o| o.def.key == "gamma").unwrap();
        stage(&mut s, gamma, Some(16));
        apply(&mut s);
        drain(&mut s, std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(s.opts[gamma].wanted, Some(16));
        assert!(
            std::fs::read_to_string(&s.path)
                .unwrap()
                .contains("gamma = 16")
        );
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        s.menu.editor.job = Some(receive);
        assert!(drain(&mut s, std::time::Duration::ZERO).is_err());
        assert!(busy(&s));
        send.send(Err("disk failure".into())).unwrap();
        assert!(
            drain(&mut s, std::time::Duration::from_secs(1))
                .unwrap_err()
                .contains("disk failure")
        );
        assert!(!busy(&s));
        std::fs::remove_file(&s.path).unwrap();
        std::fs::remove_file(dir.join("settings.write-lock")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn unsupported_and_consumerless_values_are_rejected_without_staging() {
        let mut s = sample(Default::default());
        for key in [
            "crowd_density",
            "traffic_density",
            "desired_fps",
            "texture_quality",
        ] {
            let index = s.opts.iter().position(|o| o.def.key == key).unwrap();
            stage(&mut s, index, Some(0));
            assert_eq!(count(&s), 0, "{key}");
            assert!(s.menu.note.is_some());
        }
        stage(&mut s, usize::MAX, Some(0));
        assert_eq!(count(&s), 0);
    }

    fn sample(path: PathBuf) -> State {
        State {
            path,
            file: file::File::parse("; retain\n[layer]\nunknown = keep\n"),
            opts: super::super::SETTINGS
                .iter()
                .map(|def| super::super::Opt {
                    def,
                    wanted: None,
                    running: None,
                    queued: None,
                    title: None,
                    observed: None,
                    env: None,
                })
                .collect(),
            menu: menu::Menu::default(),
            manager: None,
            live: false,
            applied: false,
        }
    }

    fn settle(s: &mut State) {
        let receiver = s.menu.editor.job.take().expect("one bounded job");
        let result = receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        finish(s, result);
    }

    #[test]
    fn saved_transaction_preserves_legacy_text_and_restart_and_title_queue_policies() {
        let dir = std::env::temp_dir().join(format!("argenlarp-apply-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        let mut s = sample(path.clone());
        s.live = true;
        let find = |key| {
            super::super::SETTINGS
                .iter()
                .position(|o| o.key == key)
                .unwrap()
        };
        let resolution = find("resolution");
        let gamma = find("gamma");
        stage(&mut s, resolution, Some(2));
        stage(&mut s, gamma, Some(0));
        apply(&mut s);
        assert_eq!(
            s.opts[gamma].wanted, None,
            "publication waits for persistence"
        );
        stage(&mut s, gamma, Some(1));
        assert_eq!(selected(&s, gamma), Some(0), "edits cannot race the worker");
        settle(&mut s);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("; retain") && text.contains("unknown = keep"));
        let saved = file::File::parse(&text);
        assert!(saved.entries().any(|e| e.key == "resolution"));
        assert_eq!(count(&s), 0);
        assert_eq!(s.opts[resolution].wanted, Some(2));
        assert_eq!(
            s.opts[resolution].running, None,
            "output size remains this run's value"
        );
        assert_eq!(s.opts[resolution].queued, None, "no unsafe live resize");
        assert_eq!(s.opts[gamma].wanted, Some(0));
        assert_eq!(s.opts[gamma].running, None);
        assert_eq!(
            s.opts[gamma].queued,
            Some(Some(0)),
            "title update owns application"
        );
        defaults(&mut s);
        assert_eq!(selected(&s, gamma), None);
        assert_eq!(s.opts[gamma].wanted, Some(0));
        cancel(&mut s);
        assert_eq!(selected(&s, gamma), Some(0));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(dir.join("settings.write-lock")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn every_graphics_choice_and_legacy_alias_survives_a_profile_roundtrip() {
        for def in super::super::SETTINGS.iter().filter(|d| profile_setting(d)) {
            for value in std::iter::once("default").chain(def.choices.iter().map(|c| c.text)) {
                let text = format!(
                    "[argenlarp-graphics]\nversion=1\n[settings]\n{}={value}\n",
                    def.key
                );
                let picks = parse_profile(&text).unwrap();
                assert_eq!(picks.len(), 1);
                assert_eq!(super::super::SETTINGS[picks[0].0].key, def.key);
                assert_eq!(picks[0].1, parse(def, value).unwrap());
            }
        }
        // General settings retain the historical aliases even though unverified
        // title fields are deliberately excluded from named graphics profiles.
        let legacy = file::File::parse("; legacy\ntex_lod_scale_global=0.75\n");
        assert!(legacy.entries().any(|e| e.key == "texture_distance_all"));
    }

    #[test]
    fn profiles_use_owned_slots_and_reject_overrides_without_partial_staging() {
        let dir = std::env::temp_dir().join(format!("argenlarp-profiles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = sample(dir.join("settings.ini"));
        let texture = s
            .opts
            .iter()
            .position(|o| o.def.key == "texture_detail")
            .unwrap();
        stage(&mut s, texture, Some(2));
        s.menu.editor.slot = 3;
        save_profile(&mut s);
        settle(&mut s);
        assert!(profile_path(&s).ends_with("argenlarp/profiles/custom-1.ini"));
        cancel(&mut s);
        load_profile(&mut s);
        settle(&mut s);
        assert_eq!(selected(&s, texture), Some(2));
        assert_eq!(s.opts[texture].wanted, None);
        cancel(&mut s);
        s.opts[texture].env = Some(("full".into(), 0.0));
        load_profile(&mut s);
        settle(&mut s);
        assert_eq!(count(&s), 0);
        assert!(s.menu.note.as_deref().unwrap().contains("fixed by"));
        std::fs::remove_file(profile_path(&s)).unwrap();
        std::fs::remove_dir(dir.join("argenlarp/profiles")).unwrap();
        std::fs::remove_dir(dir.join("argenlarp")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn staging_cancel_and_defaults_do_not_publish_runtime_requests() {
        let mut s = sample(PathBuf::new());
        let i = s
            .opts
            .iter()
            .position(|o| o.def.key == "texture_detail")
            .unwrap();
        stage(&mut s, i, Some(2));
        assert_eq!(selected(&s, i), Some(2));
        assert_eq!(s.opts[i].wanted, None);
        assert_eq!(s.opts[i].running, None);
        cancel(&mut s);
        assert_eq!(count(&s), 0);
        stage(&mut s, i, Some(999));
        assert_eq!(count(&s), 0);
        defaults(&mut s);
        assert_eq!(count(&s), 0);
    }

    #[test]
    fn legacy_performance_backup_restoration_is_staged_and_keeps_the_backup() {
        let mut s = sample(Default::default());
        s.menu.values = Some(
            [
                ("performance_preset_backup".into(), "1".into()),
                (
                    "performance_preset_backup_upscaler_mode".into(),
                    "quality".into(),
                ),
                (
                    "performance_preset_backup_texture_detail".into(),
                    "full".into(),
                ),
            ]
            .into(),
        );
        restore_legacy_preset(&mut s);
        assert_eq!(count(&s), 2);
        assert!(super::super::extra::performance_backup_available(&s));
        assert!(
            s.opts
                .iter()
                .all(|opt| opt.wanted.is_none() && opt.queued.is_none())
        );
        cancel(&mut s);
        s.menu.values.as_mut().unwrap().insert(
            "performance_preset_backup_texture_detail".into(),
            "invalid".into(),
        );
        restore_legacy_preset(&mut s);
        assert_eq!(count(&s), 0, "an invalid backup stages nothing");
    }

    #[test]
    fn profiles_roundtrip_and_reject_executable_or_unsupported_fields() {
        let s = sample(PathBuf::new());
        let parsed = parse_profile(&render_profile(&s)).unwrap();
        assert!(!parsed.is_empty());
        for bad in [
            "[argenlarp-graphics]\nversion=2\n[settings]\ntexture_detail=full",
            "[argenlarp-graphics]\nversion=1\n[settings]\ntexture_detail=invalid",
            "[argenlarp-graphics]\nversion=1\n[settings]\npipeline_cache_dir=C:\\game",
            "[argenlarp-graphics]\nversion=1\n[settings]\nfirst_person=on",
            "[argenlarp-graphics]\nversion=1\n[settings]\ntexture_detail=full\ntexture_detail=full",
        ] {
            assert!(parse_profile(bad).is_err(), "{bad}");
        }
        assert!(parse_profile(&"x".repeat(MAX_PROFILE as usize + 1)).is_err());
    }

    #[test]
    fn failed_persistence_keeps_requests_and_unknown_config_unchanged() {
        let dir =
            std::env::temp_dir().join(format!("argenlarp-transaction-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Renaming a file onto a directory must fail on all supported platforms.
        let mut s = sample(dir.clone());
        let i = s
            .opts
            .iter()
            .position(|o| o.def.key == "frame_rate")
            .unwrap();
        stage(&mut s, i, Some(0));
        apply(&mut s);
        let receiver = s.menu.editor.job.take().unwrap();
        let result = receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert!(result.is_err());
        assert_eq!(s.opts[i].wanted, None);
        assert_eq!(s.opts[i].queued, None);
        assert!(s.file.text().contains("unknown = keep"));
        assert_eq!(count(&s), 1);
        let _ = std::fs::remove_file(dir.with_extension("ini.new"));
        let _ = std::fs::remove_file(dir.with_extension("write-lock"));
        std::fs::remove_dir(&dir).unwrap();
    }
}
