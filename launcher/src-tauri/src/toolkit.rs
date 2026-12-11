//! Configuration tools operate on supported settings only, never game saves.
use crate::{
    compatibility,
    config::Config,
    history,
    settings::{self, Values},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileFile {
    pub format: String,
    pub name: String,
    pub values: Values,
}
pub fn import_profile(path: &Path) -> Result<ProfileFile> {
    ensure!(
        path.is_absolute() && fs::metadata(path)?.len() <= 128 * 1024,
        "Choose a graphics profile JSON smaller than 128 KiB"
    );
    let profile: ProfileFile = serde_json::from_slice(&fs::read(path)?)?;
    ensure!(
        profile.format == "argenlarp-graphics-v1",
        "Not an ArgenLARP graphics profile"
    );
    ensure!(
        !profile.name.trim().is_empty()
            && profile.name.len() <= 80
            && !profile.name.chars().any(char::is_control),
        "Invalid profile name"
    );
    settings::validate_values(&profile.values)?;
    Ok(profile)
}
pub fn export_profile(base: &Path, profile: ProfileFile) -> Result<PathBuf> {
    ensure!(
        profile.format == "argenlarp-graphics-v1",
        "Unknown profile format"
    );
    settings::validate_values(&profile.values)?;
    ensure!(
        !profile.name.trim().is_empty()
            && profile.name.len() <= 80
            && !profile.name.chars().any(char::is_control),
        "Invalid profile name"
    );
    let directory = base.join("exports");
    fs::create_dir_all(&directory)?;
    let path = directory.join(format!("graphics-{}-{}.json", history::now(), unique()));
    settings::atomic_write(&path, &serde_json::to_vec_pretty(&profile)?)?;
    Ok(path)
}
fn unique() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Backup {
    format: String,
    created: u64,
    config: Config,
    settings_path: PathBuf,
    values: Values,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    id: String,
    created: u64,
    settings_path: PathBuf,
}
fn read_backup(base: &Path, id: &str) -> Result<Backup> {
    ensure!(
        !id.is_empty() && id.len() <= 100 && id.bytes().all(|b| b.is_ascii_digit() || b == b'-'),
        "Invalid backup identifier"
    );
    let path = base.join("config-backups").join(format!("{id}.json"));
    ensure!(
        fs::metadata(&path)?.len() <= 1024 * 1024,
        "Backup exceeds 1 MiB"
    );
    let backup: Backup = serde_json::from_slice(&fs::read(path)?)?;
    ensure!(
        backup.format == "argenlarp-config-v1",
        "Unsupported configuration backup"
    );
    backup.config.validate()?;
    settings::validate_values(&backup.values)?;
    Ok(backup)
}
pub fn backups(base: &Path) -> Result<Vec<BackupInfo>> {
    let directory = base.join("config-backups");
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(directory)?.take(128).flatten() {
        if let Some(id) = entry.path().file_stem().and_then(|s| s.to_str())
            && let Ok(backup) = read_backup(base, id)
        {
            entries.push(BackupInfo {
                id: id.into(),
                created: backup.created,
                settings_path: backup.settings_path,
            });
        }
    }
    entries.sort_by_key(|a| std::cmp::Reverse(a.created));
    Ok(entries)
}
pub fn create_backup(base: &Path, config: &Config) -> Result<Vec<BackupInfo>> {
    config.validate()?;
    config.validate_data_paths()?;
    ensure!(
        backups(base)?.len() < 100,
        "100 configuration backups already exist. Archive some files from the configuration folder first."
    );
    let path = compatibility::settings_path(config)?;
    let backup = Backup {
        format: "argenlarp-config-v1".into(),
        created: history::now(),
        config: config.clone(),
        values: settings::snapshot(&path)?.values,
        settings_path: path,
    };
    let destination =
        base.join("config-backups")
            .join(format!("{}-{}.json", history::now(), unique()));
    settings::atomic_write(&destination, &serde_json::to_vec_pretty(&backup)?)?;
    backups(base)
}
pub fn restore(
    base: &Path,
    current: &Config,
    id: &str,
    revision: &str,
) -> Result<(Config, settings::Snapshot)> {
    let backup = read_backup(base, id)?;
    current.validate_data_paths()?;
    let path = compatibility::settings_path(current)?;
    ensure!(
        path == backup.settings_path,
        "This backup belongs to another title/data folder. Select its original data folder before restoring."
    );
    let mut restored = backup.config;
    restored.paths = current.paths.clone();
    restored.validate()?;
    ensure!(
        settings::snapshot(&path)?.revision == revision,
        "Runtime settings changed outside the launcher. Reload before restoring."
    );
    // Every replacement first creates a recovery backup of current preferences.
    create_backup(base, current)?;
    let before = settings::read_optional(&path)?;
    let snapshot = settings::save_checked(&path, &settings::replacement(&backup.values), revision)?;
    if let Err(error) = restored.save(base) {
        let _guard = settings::write_lock(&path)?;
        ensure!(
            settings::snapshot(&path)?.revision == snapshot.revision,
            "Preference write failed and settings changed again. Recovery backup retained; no external edits were overwritten."
        );
        settings::atomic_write(&path, before.as_bytes())
            .context("Restoring original graphics after preference write failed")?;
        return Err(error);
    }
    Ok((restored, snapshot))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_import_and_backup_traversal_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("profile.json");
        fs::write(
            &file,
            br#"{"format":"argenlarp-graphics-v1","name":"bad","values":{"invented":"on"}}"#,
        )
        .unwrap();
        assert!(import_profile(&file).is_err());
        assert!(read_backup(dir.path(), "../escape").is_err());
    }
    #[test]
    fn profile_export_is_unique_and_roundtrips_supported_values() {
        let dir = tempfile::tempdir().unwrap();
        let p = || ProfileFile {
            format: "argenlarp-graphics-v1".into(),
            name: "My profile".into(),
            values: [("frame_rate".into(), "40".into())].into(),
        };
        let a = export_profile(dir.path(), p()).unwrap();
        let b = export_profile(dir.path(), p()).unwrap();
        assert_ne!(a, b);
        assert_eq!(import_profile(&a).unwrap().values["frame_rate"], "40");
    }
    #[test]
    fn backup_restore_checks_revision_and_preserves_unknown_settings_and_paths() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.paths.data_dir = dir.path().join("data");
        config.paths.cache_dir = dir.path().join("cache");
        let path = compatibility::settings_path(&config).unwrap();
        settings::atomic_write(
            &path,
            b"[picture]\nframe_rate=40\nfuture=keep\n; original comment\n",
        )
        .unwrap();
        let backup = create_backup(dir.path(), &config).unwrap().remove(0);
        let saved = settings::snapshot(&path).unwrap();
        settings::save_checked(
            &path,
            &Values::from([("frame_rate".into(), "60".into())]),
            &saved.revision,
        )
        .unwrap();
        assert!(restore(dir.path(), &config, &backup.id, &saved.revision).is_err());
        let current = settings::snapshot(&path).unwrap();
        let (restored, snapshot) =
            restore(dir.path(), &config, &backup.id, &current.revision).unwrap();
        assert_eq!(snapshot.values["frame_rate"], "40");
        assert_eq!(restored.paths, config.paths);
        assert!(fs::read_to_string(&path).unwrap().contains("future=keep"));
        assert!(backups(dir.path()).unwrap().len() >= 2);
    }
}
