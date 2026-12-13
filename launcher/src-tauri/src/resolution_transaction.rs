//! Startup output transaction. A settings write never certifies presentation.
use crate::settings::{self, Values};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Default, Deserialize, Serialize)]
struct Record {
    last_presented: Option<String>,
    pending: Option<String>,
}

pub struct Transaction {
    settings: PathBuf,
    requested: String,
    record: Record,
    confirmed: bool,
}

fn record_path(settings: &Path) -> PathBuf { settings.with_file_name("argenlarp-output-state.json") }

#[cfg(windows)]
pub fn validate_display(requested: &str) -> Result<()> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let expected = settings::title::output_choice(requested).ok_or_else(|| anyhow::anyhow!("Invalid output size"))?;
    let mut monitor = MONITORINFOEXW::default();
    monitor.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let handle = unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST) };
    ensure!(unsafe { GetMonitorInfoW(handle, &mut monitor.monitorInfo) } != 0, "Cannot enumerate the active display");
    for i in 0..4096 {
        let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        if unsafe { EnumDisplaySettingsW(monitor.szDevice.as_ptr(), i, &mut mode) } == 0 { break; }
        if expected == (mode.dmPelsWidth, mode.dmPelsHeight) && mode.dmBitsPerPel >= 24 { return Ok(()); }
    }
    anyhow::bail!("Output {requested} is unavailable on the active monitor. Select a supported resolution; saved profiles are preserved.")
}

#[cfg(not(windows))]
pub fn validate_display(_: &str) -> Result<()> { anyhow::bail!("Windows display enumeration is unavailable") }

impl Transaction {
    pub fn begin(settings: &Path, requested: Option<String>) -> Result<Option<Self>> {
        let Some(requested) = requested else { return Ok(None); };
        ensure!(settings::title::output_choice(&requested).is_some(), "Invalid startup resolution");
        let mut record: Record = match std::fs::read(record_path(settings)) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Record::default(),
            Err(e) => return Err(e.into()),
        };
        record.pending = Some(requested.clone());
        settings::atomic_write(&record_path(settings), &serde_json::to_vec_pretty(&record)?)?;
        Ok(Some(Self { settings: settings.into(), requested, record, confirmed: false }))
    }

    pub fn observe(&mut self, line: &str) -> Result<bool> {
        let Some(size) = line.strip_prefix("ARGENLARP_OUTPUT_PRESENTED:") else { return Ok(false); };
        let size = size.trim();
        ensure!(size == self.requested, "Presented output {size} differs from requested {}", self.requested);
        if !self.confirmed {
            self.record.last_presented = Some(self.requested.clone());
            self.record.pending = None;
            settings::atomic_write(&record_path(&self.settings), &serde_json::to_vec_pretty(&self.record)?)?;
            self.confirmed = true;
        }
        Ok(true)
    }

    pub fn failed_startup(&mut self) -> Result<bool> {
        if self.confirmed { return Ok(false); }
        let _lock = settings::write_lock(&self.settings)?;
        // Never overwrite a selection made in F10 during this run.
        if settings::load(&self.settings)?.get("resolution") != Some(&self.requested) { return Ok(false); }
        let previous = self.record.last_presented.clone().unwrap_or_else(|| "default".into());
        settings::save(&self.settings, &Values::from([("resolution".into(), previous)]))?;
        self.record.pending = None;
        settings::atomic_write(&record_path(&self.settings), &serde_json::to_vec_pretty(&self.record)?)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_matching_successful_present_commits_and_failure_restores_previous() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.ini");
        let save = |v: &str| settings::save(&p, &Values::from([("resolution".into(), v.into())])).unwrap();
        save("1920x1080");
        let mut t = Transaction::begin(&p, Some("1920x1080".into())).unwrap().unwrap();
        assert!(!t.observe("swap chain: presenting to a window").unwrap());
        assert!(t.observe("ARGENLARP_OUTPUT_PRESENTED:1280x720").is_err());
        assert!(t.observe("ARGENLARP_OUTPUT_PRESENTED:1920x1080").unwrap());
        save("1280x720");
        let mut t = Transaction::begin(&p, Some("1280x720".into())).unwrap().unwrap();
        assert!(t.failed_startup().unwrap());
        assert_eq!(settings::load(&p).unwrap()["resolution"], "1920x1080");
        save("1280x720");
        let mut t = Transaction::begin(&p, Some("1280x720".into())).unwrap().unwrap();
        save("2560x1440");
        assert!(!t.failed_startup().unwrap());
        assert_eq!(settings::load(&p).unwrap()["resolution"], "2560x1440");
    }
}
