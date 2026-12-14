//! Atomic UI preferences shared by F10 and named ArgenLARP graphics profiles.
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Copy, Default)]
struct Preferences { notifications: usize, pipelines: usize, generation: usize, vsync: usize, tearing: usize }
static PREFS: Mutex<Preferences> = Mutex::new(Preferences { notifications: 0, pipelines: 0, generation: 0, vsync: 0, tearing: 0 });
pub const LABELS: [&str; 5] = ["Show runtime notifications", "Show pipeline compilation status", "Show Frame Generation status", "VSync", "Allow tearing"];
pub const CHOICES: [&[&str]; 5] = [&["on", "off"], &["inherit", "off", "on"], &["inherit", "off", "on"], &["default", "off", "on"], &["on", "off"]];

fn path(settings: &Path) -> PathBuf { settings.with_file_name("argenlarp-graphics-center.ini") }
fn text(p: Preferences) -> String {
    format!("[argenlarp-graphics-center]\nversion=1\nnotifications={}\npipelines={}\ngeneration={}\nvsync={}\ntearing={}\n", CHOICES[0][p.notifications], CHOICES[1][p.pipelines], CHOICES[2][p.generation], CHOICES[3][p.vsync], CHOICES[4][p.tearing])
}
fn apply(p: Preferences) {
    larp_gpu::visibility::set_notifications(p.notifications == 0);
    larp_gpu::visibility::set_pipeline(p.pipelines as u8);
    larp_gpu::visibility::set_generation(p.generation as u8);
    larp_gpu::center::set_presentation_policy(p.vsync as u8, p.tearing == 0);
}
fn legacy_resolution_locked(value: Option<&str>) -> bool { value == Some("1") }
fn parse(text: &str) -> Result<Preferences, &'static str> {
    let mut p = Preferences::default();
    let mut version = false;
    let mut seen = std::collections::HashSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with([';', '#', '[']) { continue; }
        let (k,v) = line.split_once('=').ok_or("Invalid preference line")?;
        let (k,v) = (k.trim(),v.trim());
        if !seen.insert(k) { return Err("Duplicate preference"); }
        let (slot, choices) = match k {
            "version" if v == "1" => { version=true; continue; }
            "notifications" => (&mut p.notifications, CHOICES[0]),
            "pipelines" => (&mut p.pipelines, CHOICES[1]),
            "generation" => (&mut p.generation, CHOICES[2]),
            "vsync" => (&mut p.vsync, CHOICES[3]),
            "tearing" => (&mut p.tearing, CHOICES[4]),
            _ => return Err("Unsupported graphics preference"),
        };
        *slot = choices.iter().position(|c| *c == v).ok_or("Invalid preference value")?;
    }
    if !version { return Err("Unsupported graphics preference version"); }
    Ok(p)
}
pub(crate) fn load(settings: &Path) {
    match std::fs::read_to_string(path(settings)) {
        Ok(t) => match parse(&t) {
            Ok(p) => { apply(p); *PREFS.lock().unwrap_or_else(|e|e.into_inner()) = p; }
            Err(e) => tracing::warn!(error=e, "ArgenLARP graphics preferences preserved but not applied"),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
        Err(e) => tracing::warn!(%e,"ArgenLARP graphics preferences could not be read"),
    }
}
pub fn value(i: usize) -> usize {
    let p = *PREFS.lock().unwrap_or_else(|e|e.into_inner());
    [p.notifications,p.pipelines,p.generation,p.vsync,p.tearing][i]
}
fn visibility_label(master: bool, mode: usize) -> String {
    let state = if larp_gpu::visibility::resolve(master, mode as u8) { "✓ Visible" } else { "X Oculto" };
    if mode == 0 { format!("{state} (heredado)") } else { state.into() }
}
pub fn display(i: usize) -> String {
    let p = *PREFS.lock().unwrap_or_else(|e|e.into_inner());
    match i {
        0 => if p.notifications == 0 { "✓ Visible" } else { "X Oculto" }.into(),
        1 => visibility_label(p.notifications == 0, p.pipelines),
        2 => visibility_label(p.notifications == 0, p.generation),
        _ => CHOICES[i][[p.notifications,p.pipelines,p.generation,p.vsync,p.tearing][i]].into(),
    }
}
pub fn change(settings: &Path, i: usize, to: usize) -> Result<(), String> {
    if i >= CHOICES.len() || to >= CHOICES[i].len() { return Err("Invalid graphics preference".into()); }
    let destination = path(settings);
    let previous = super::super::super::read_settings(&destination).map_err(|e|e.to_string())?;
    let mut p = previous.as_deref().map(parse).transpose().map_err(str::to_owned)?.unwrap_or_default();
    match i { 0 => p.notifications=to, 1 => p.pipelines=to, 2 => p.generation=to, 3 => p.vsync=to, _ => p.tearing=to }
    super::super::super::save(&destination,previous.as_deref(),&text(p)).map_err(|e|e.to_string())?;
    apply(p);
    *PREFS.lock().unwrap_or_else(|e|e.into_inner()) = p;
    Ok(())
}

/// Enumerate the game window's monitor, retaining refresh rates for diagnostics.
/// The title owns output-sized heaps created at startup, so output changes
/// require a restart even though the host swapchain itself supports resize.
pub fn resolutions() -> Vec<(String, Vec<u32>)> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let mut monitor = MONITORINFOEXW::default();
    monitor.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let handle = unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST) };
    if unsafe { GetMonitorInfoW(handle, &mut monitor.monitorInfo) } == 0 { return Vec::new(); }
    let mut modes: std::collections::BTreeMap<String, Vec<u32>> = Default::default();
    for i in 0..4096 {
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        if unsafe { EnumDisplaySettingsW(monitor.szDevice.as_ptr(), i, &mut mode) } == 0 { break; }
        let name = format!("{}x{}", mode.dmPelsWidth, mode.dmPelsHeight);
        if mode.dmBitsPerPel < 24 || larp_game::settings::output_choice(&name).is_none() { continue; }
        let rates = modes.entry(name).or_default();
        if mode.dmDisplayFrequency > 1 && !rates.contains(&mode.dmDisplayFrequency) { rates.push(mode.dmDisplayFrequency); }
    }
    let mut modes: Vec<_> = modes.into_iter().collect();
    modes.sort_by_key(|(n, _)| larp_game::settings::output_choice(n).map(|(w,h)| u64::from(w)*u64::from(h)));
    for (_, rates) in &mut modes { rates.sort_unstable(); }
    modes
}

pub fn saved_resolution(settings: &Path) -> Result<Option<String>, String> {
    let destination = settings.with_file_name("argenlarp-launch-settings.json");
    let previous = super::super::super::read_settings(&destination).map_err(|e| e.to_string())?;
    let values: std::collections::BTreeMap<String, String> = previous.as_deref()
        .map(serde_json::from_str).transpose().map_err(|e| format!("Invalid launch settings: {e}"))?.unwrap_or_default();
    Ok(values.get("resolution").cloned())
}

pub fn set_resolution(settings: &Path, chosen: &str) -> Result<String, String> {
    if legacy_resolution_locked(std::env::var("ARGENLARP_LEGACY_RESOLUTION").ok().as_deref()) {
        return Err("Resolution unchanged: reset the legacy launch-resolution override in the ArgenLARP launcher first".into());
    }
    if !resolutions().iter().any(|(n,_)| n == chosen) { return Err("Selected mode is unavailable on the active monitor".into()); }
    let destination=settings.with_file_name("argenlarp-launch-settings.json");
    let previous=super::super::super::read_settings(&destination).map_err(|e|e.to_string())?;
    let mut values:std::collections::BTreeMap<String,String>=previous.as_deref().map(serde_json::from_str).transpose().map_err(|e|format!("Existing launch settings are invalid: {e}"))?.unwrap_or_default();
    values.insert("resolution".into(),chosen.into());
    let text=serde_json::to_string_pretty(&values).map_err(|e|e.to_string())?;
    super::super::super::save(&destination,previous.as_deref(),&text).map_err(|e|e.to_string())?;
    Ok(format!("Saved {chosen}; RESTART REQUIRED. Current renderer remains active."))
}

#[cfg(test)]
mod tests {
    #[test]
    fn indicators_follow_effective_visibility_including_inheritance() {
        for master in [false, true] {
            assert_eq!(super::visibility_label(master, 0), format!("{} (heredado)", if master { "✓ Visible" } else { "X Oculto" }));
            assert_eq!(super::visibility_label(master, 1), "X Oculto");
            assert_eq!(super::visibility_label(master, 2), "✓ Visible");
        }
    }
    #[test]
    fn a_legacy_launch_override_blocks_saving_a_shadowed_resolution() {
        assert!(super::legacy_resolution_locked(Some("1")));
        for value in [None, Some("0"), Some("true")] {
            assert!(!super::legacy_resolution_locked(value));
        }
    }

    #[test]
    fn preferences_validate_before_commit_and_roundtrip_independent_overrides() {
        let p = super::Preferences{notifications:1,pipelines:2,generation:1,vsync:2,tearing:1};
        let got=super::parse(&super::text(p)).unwrap();
        assert_eq!((got.notifications,got.pipelines,got.generation),(1,2,1));
        assert_eq!((got.vsync,got.tearing),(2,1));
        assert_eq!(super::parse("version=1\n").unwrap().vsync,0);
        assert!(super::parse("version=2\n").is_err());
        assert!(super::parse("version=1\npipelines=maybe\n").is_err());
        assert!(super::parse("version=1\npipelines=on\npipelines=off\n").is_err());
    }
}
