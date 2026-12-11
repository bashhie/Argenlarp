//! A bounded local session journal. No game data or environment values are stored.
use crate::{config::Config, process::Kind, settings};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    id: String,
    kind: Kind,
    executable: String,
    console: String,
    started: u64,
    ended: Option<u64>,
    exit_code: Option<i64>,
    failed: bool,
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn list(base: &Path) -> Result<Vec<Entry>> {
    let path = base.join("launch-history.json");
    if !path.is_file() {
        return Ok(Vec::new());
    }
    ensure!(
        fs::metadata(&path)?.len() <= 128 * 1024,
        "Launch history exceeds its size limit"
    );
    let mut entries: Vec<Entry> = serde_json::from_slice(&fs::read(path)?)?;
    entries.truncate(30);
    Ok(entries)
}
pub fn start(base: &Path, config: &Config, kind: Kind, pid: u32) -> Result<String> {
    let _guard = settings::write_lock(&base.join("launch-history.json"))?;
    let mut entries = list(base)?;
    let id = format!("{}-{pid}", now());
    entries.insert(
        0,
        Entry {
            id: id.clone(),
            kind,
            executable: config.paths.larp_exe.display().to_string(),
            console: config.launch.console.clone(),
            started: now(),
            ended: None,
            exit_code: None,
            failed: false,
        },
    );
    entries.truncate(30);
    settings::atomic_write(
        &base.join("launch-history.json"),
        &serde_json::to_vec_pretty(&entries)?,
    )?;
    Ok(id)
}
pub fn finish(base: &Path, id: &str, exit: Option<i64>, failed: bool) -> Result<()> {
    let _guard = settings::write_lock(&base.join("launch-history.json"))?;
    let mut entries = list(base)?;
    if let Some(entry) = entries.iter_mut().find(|e| e.id == id) {
        entry.ended = Some(now());
        entry.exit_code = exit;
        entry.failed = failed;
    }
    settings::atomic_write(
        &base.join("launch-history.json"),
        &serde_json::to_vec_pretty(&entries)?,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn journal_is_bounded_and_completion_survives_reload() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::default();
        for pid in 1..=35 {
            start(dir.path(), &config, Kind::Inspect, pid).unwrap();
        }
        let id = list(dir.path()).unwrap()[0].id.clone();
        finish(dir.path(), &id, Some(7), true).unwrap();
        let entries = list(dir.path()).unwrap();
        assert_eq!(entries.len(), 30);
        assert!(entries[0].failed);
        assert_eq!(entries[0].exit_code, Some(7));
    }
}
