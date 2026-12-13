//! Recoverable runtime-only replacements. Journals never name arbitrary files.
use crate::{runtime_install, settings};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::NamedTempFile;

const BACKUPS: &str = ".argenlarp-runtime-backups";
const STAGING: &str = ".argenlarp-runtime-staging";

/// The OS releases this lock on exit, including a crash. Keep it for the entire
/// child lifetime so another launcher cannot replace libraries in a running game.
pub fn lock(root: &Path) -> Result<fs::File> {
    let path = runtime_install::destination(root, "", ".argenlarp-runtime.lock")?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    file.try_lock().map_err(|error| anyhow::anyhow!(
        "Another launcher is using this runtime; close its operation before replacing or launching libraries: {error}"
    ))?;
    let staging = staging_dir(root)?;
    // Only our named regular staging files are owned here. Unknown files and
    // directories are retained; no shared cache or user-selected path is removed.
    for entry in fs::read_dir(staging)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("stage-")
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            let safe = runtime_install::destination(root, STAGING, &name)?;
            fs::remove_file(safe)?;
        }
    }
    Ok(file)
}

fn staging_dir(root: &Path) -> Result<PathBuf> {
    let resolved = crate::config::writable_dir(root)?;
    let path = resolved.join(STAGING);
    ensure!(
        crate::config::writable_dir(&path)? == path,
        "Runtime staging folder cannot escape the installation"
    );
    fs::create_dir_all(&path)?;
    Ok(path)
}

pub fn stage_file(root: &Path) -> Result<NamedTempFile> {
    Ok(tempfile::Builder::new()
        .prefix("stage-")
        .tempfile_in(staging_dir(root)?)?)
}
pub struct Replacement {
    pub relative: PathBuf,
    pub file: Option<NamedTempFile>,
}
#[derive(Deserialize, Serialize)]
struct Entry {
    relative: PathBuf,
    original: Option<String>,
    installed: Option<String>,
}
#[derive(Deserialize, Serialize)]
struct Journal {
    complete: bool,
    entries: Vec<Entry>,
}
#[derive(Serialize)]
pub struct Backup {
    pub id: String,
    pub files: Vec<PathBuf>,
}
fn digest(path: &Path) -> Result<Option<String>> {
    match fs::File::open(path) {
        Ok(file) => Ok(Some(runtime_install::hash(file)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
pub fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    ensure!(
        !cancel.load(Ordering::Acquire),
        "Runtime operation cancelled; previous libraries are intact"
    );
    Ok(())
}
fn backup_root(root: &Path) -> Result<PathBuf> {
    let resolved = crate::config::writable_dir(root)?;
    let backups = resolved.join(BACKUPS);
    if backups.exists() {
        ensure!(
            backups.canonicalize()? == backups,
            "Backup folder cannot be a junction or symbolic link"
        );
    }
    Ok(backups)
}
fn allowed(relative: &Path) -> bool {
    crate::packages::PACKAGES.iter().any(|p| {
        p.members
            .iter()
            .any(|m| Path::new(p.folder).join(m.name) == relative)
    })
}
fn target(root: &Path, relative: &Path) -> Result<PathBuf> {
    ensure!(
        allowed(relative),
        "Backup names a file outside the runtime catalog"
    );
    runtime_install::destination(
        root,
        "",
        relative.to_str().context("Invalid backup file name")?,
    )
}
fn read(root: &Path, id: &str) -> Result<(PathBuf, Journal)> {
    ensure!(
        id.starts_with("txn-") && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        "Invalid backup ID"
    );
    let dir = backup_root(root)?.join(id);
    ensure!(
        dir.canonicalize()? == dir,
        "Backup cannot be a junction or symbolic link"
    );
    let path = dir.join("manifest.json");
    ensure!(
        fs::metadata(&path)?.len() <= 1024 * 1024,
        "Backup manifest is too large"
    );
    let journal: Journal = serde_json::from_slice(&fs::read(path)?)?;
    ensure!(
        !journal.entries.is_empty() && journal.entries.len() <= 128,
        "Invalid backup entry count"
    );
    let mut seen = HashSet::new();
    for (i, entry) in journal.entries.iter().enumerate() {
        target(root, &entry.relative)?;
        ensure!(
            seen.insert(entry.relative.clone()),
            "Duplicate backup destination"
        );
        if let Some(expected) = &entry.original {
            let file = dir.join(i.to_string());
            ensure!(file.canonicalize()? == file, "Backup file cannot be a link");
            ensure!(
                digest(&file)?.as_ref() == Some(expected),
                "Backup checksum mismatch"
            );
        }
    }
    Ok((dir, journal))
}
fn record(dir: &Path, journal: &Journal) -> Result<()> {
    settings::atomic_write(&dir.join("manifest.json"), &serde_json::to_vec(journal)?)
}
fn rollback(root: &Path, dir: &Path, journal: &Journal) -> Result<()> {
    for (i, entry) in journal.entries.iter().enumerate().rev() {
        let dest = target(root, &entry.relative)?;
        let current = digest(&dest)?;
        if current == entry.original {
            continue;
        }
        ensure!(
            current == entry.installed,
            "{} changed externally; backup retained for manual recovery",
            dest.display()
        );
        if entry.original.is_some() {
            let mut restored = stage_file(root)?;
            std::io::copy(&mut fs::File::open(dir.join(i.to_string()))?, &mut restored)?;
            restored.as_file().sync_all()?;
            restored.persist(&dest)?;
        } else {
            fs::remove_file(&dest)?;
        }
    }
    Ok(())
}
/// Called before a runtime starts or another mutation begins. Interrupted writes
/// are rolled back only when current bytes still match this transaction.
pub fn recover(root: &Path) -> Result<()> {
    let backups = backup_root(root)?;
    if !backups.exists() {
        return Ok(());
    }
    for item in fs::read_dir(backups)? {
        let item = item?;
        if !item.path().join("manifest.json").exists() {
            continue;
        }
        let (dir, mut journal) = read(root, &item.file_name().to_string_lossy())?;
        if !journal.complete {
            rollback(root, &dir, &journal)?;
            journal.complete = true;
            record(&dir, &journal)?;
        }
    }
    Ok(())
}
pub fn list(root: &Path) -> Result<Vec<Backup>> {
    let backups = backup_root(root)?;
    let mut result = vec![];
    if backups.exists() {
        for item in fs::read_dir(backups)? {
            let item = item?;
            if !item.path().join("manifest.json").exists() {
                continue;
            }
            let id = item.file_name().to_string_lossy().into_owned();
            let (_, journal) = read(root, &id)?;
            if journal.complete {
                result.push(Backup {
                    id,
                    files: journal.entries.into_iter().map(|e| e.relative).collect(),
                });
            }
        }
    }
    result.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(result)
}
pub fn commit(root: &Path, replacements: Vec<Replacement>, cancel: &AtomicBool) -> Result<()> {
    apply(root, replacements, cancel, |_| Ok(()))
}
fn apply(
    root: &Path,
    mut replacements: Vec<Replacement>,
    cancel: &AtomicBool,
    mut before_write: impl FnMut(usize) -> Result<()>,
) -> Result<()> {
    if replacements.is_empty() {
        return Ok(());
    }
    check_cancel(cancel)?;
    let mut seen = HashSet::new();
    for replacement in &replacements {
        target(root, &replacement.relative)?;
        ensure!(
            seen.insert(replacement.relative.clone()),
            "Duplicate runtime destination"
        );
    }
    // Staged new files already occupy their bytes. Reserve the exact size of
    // originals that this transaction will copy before changing any target.
    let backup_bytes = replacements.iter().try_fold(0u64, |sum, replacement| -> Result<u64> {
        let path = target(root, &replacement.relative)?;
        let size = match fs::metadata(path) {
            Ok(metadata) => metadata.len(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
            Err(error) => return Err(error.into()),
        };
        sum.checked_add(size).context("Runtime backup size overflow")
    })?;
    crate::disk_space::preflight(root, backup_bytes)?;
    let backups = backup_root(root)?;
    fs::create_dir_all(&backups)?;
    let pending = tempfile::Builder::new()
        .prefix("txn-")
        .tempdir_in(backups)?;
    let mut journal = Journal {
        complete: false,
        entries: vec![],
    };
    // Every original is flushed and hashed before the first destination changes.
    for (i, replacement) in replacements.iter().enumerate() {
        check_cancel(cancel)?;
        let dest = target(root, &replacement.relative)?;
        let original = digest(&dest)?;
        if original.is_some() {
            let backup = pending.path().join(i.to_string());
            fs::copy(&dest, &backup)?;
            fs::OpenOptions::new()
                .write(true)
                .open(&backup)?
                .sync_all()?;
            ensure!(
                digest(&backup)? == original,
                "Runtime changed while preparing backup"
            );
        }
        journal.entries.push(Entry {
            relative: replacement.relative.clone(),
            original,
            installed: replacement
                .file
                .as_ref()
                .map(|f| digest(f.path()))
                .transpose()?
                .flatten(),
        });
    }
    check_cancel(cancel)?;
    record(pending.path(), &journal)?;
    let dir = pending.keep();
    let installed = (|| -> Result<()> {
        for (i, (replacement, entry)) in replacements.iter_mut().zip(&journal.entries).enumerate() {
            before_write(i)?;
            check_cancel(cancel)?;
            let dest = target(root, &entry.relative)?;
            ensure!(
                digest(&dest)? == entry.original,
                "Runtime changed externally before replacement"
            );
            if let Some(file) = replacement.file.take() {
                fs::create_dir_all(dest.parent().unwrap())?;
                file.persist(&dest)?;
            } else if dest.exists() {
                fs::remove_file(&dest)?;
            }
            ensure!(
                digest(&dest)? == entry.installed,
                "Runtime failed verification after replacement"
            );
        }
        journal.complete = true;
        record(&dir, &journal)
    })();
    if let Err(error) = installed {
        journal.complete = false;
        rollback(root, &dir, &journal).with_context(|| {
            format!(
                "{error:#}; rollback incomplete; backups at {}",
                dir.display()
            )
        })?;
        journal.complete = true;
        record(&dir, &journal)?;
        return Err(error).context("Runtime operation rolled back; previous libraries restored");
    }
    Ok(())
}
pub fn restore(root: &Path, id: &str) -> Result<()> {
    let _lease = lock(root)?;
    recover(root)?;
    let (dir, journal) = read(root, id)?;
    let mut replacements = vec![];
    for (i, entry) in journal.entries.iter().enumerate() {
        let file = if entry.original.is_some() {
            let mut file = stage_file(root)?;
            std::io::copy(&mut fs::File::open(dir.join(i.to_string()))?, &mut file)?;
            file.as_file().sync_all()?;
            Some(file)
        } else {
            None
        };
        replacements.push(Replacement {
            relative: entry.relative.clone(),
            file,
        });
    }
    // Restoration itself backs up the current versions, so it can be undone.
    commit(root, replacements, &AtomicBool::new(false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn replacement(root: &Path, relative: &str) -> Replacement {
        let mut file = NamedTempFile::new_in(root).unwrap();
        file.write_all(b"replacement").unwrap();
        Replacement {
            relative: relative.into(),
            file: Some(file),
        }
    }
    #[test]
    fn failure_and_cancellation_after_first_write_restore_every_original() {
        for cancel_after_first in [false, true] {
            let t = tempfile::tempdir().unwrap();
            fs::create_dir(t.path().join("dlss")).unwrap();
            fs::write(t.path().join("dlss/nvngx_dlss.dll"), "original").unwrap();
            fs::write(t.path().join("unrelated.ini"), "preserve").unwrap();
            let cancel = AtomicBool::new(false);
            let replacements = vec![
                replacement(t.path(), "dlss/nvngx_dlss.dll"),
                replacement(t.path(), "SDL3.dll"),
            ];
            assert!(
                apply(t.path(), replacements, &cancel, |i| {
                    if i == 1 {
                        if cancel_after_first {
                            cancel.store(true, Ordering::Release);
                        } else {
                            anyhow::bail!("simulated locked destination");
                        }
                    }
                    Ok(())
                })
                .is_err()
            );
            assert_eq!(
                fs::read(t.path().join("dlss/nvngx_dlss.dll")).unwrap(),
                b"original"
            );
            assert!(!t.path().join("SDL3.dll").exists());
            assert_eq!(
                fs::read(t.path().join("unrelated.ini")).unwrap(),
                b"preserve"
            );
        }
    }
    #[test]
    fn restore_preserves_current_versions_and_rejects_corrupt_backup() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("SDL3.dll"), "original").unwrap();
        commit(
            t.path(),
            vec![replacement(t.path(), "SDL3.dll")],
            &AtomicBool::new(false),
        )
        .unwrap();
        let id = list(t.path()).unwrap().remove(0).id;
        restore(t.path(), &id).unwrap();
        assert_eq!(fs::read(t.path().join("SDL3.dll")).unwrap(), b"original");
        assert_eq!(list(t.path()).unwrap().len(), 2);
        fs::write(
            backup_root(t.path()).unwrap().join(&id).join("0"),
            "tampered",
        )
        .unwrap();
        assert!(restore(t.path(), &id).is_err());
        assert_eq!(fs::read(t.path().join("SDL3.dll")).unwrap(), b"original");
        assert!(restore(t.path(), "../escape").is_err());
    }
    #[test]
    fn interrupted_transaction_recovers_before_another_operation() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("SDL3.dll"), "original").unwrap();
        commit(
            t.path(),
            vec![replacement(t.path(), "SDL3.dll")],
            &AtomicBool::new(false),
        )
        .unwrap();
        let id = list(t.path()).unwrap().remove(0).id;
        let (dir, mut journal) = read(t.path(), &id).unwrap();
        journal.complete = false;
        record(&dir, &journal).unwrap();
        recover(t.path()).unwrap();
        assert_eq!(fs::read(t.path().join("SDL3.dll")).unwrap(), b"original");
    }
    #[test]
    fn unrelated_and_duplicate_destinations_never_change_files() {
        let t = tempfile::tempdir().unwrap();
        for names in [vec!["settings.ini"], vec!["SDL3.dll", "SDL3.dll"]] {
            let entries = names
                .into_iter()
                .map(|n| replacement(t.path(), n))
                .collect();
            assert!(commit(t.path(), entries, &AtomicBool::new(false)).is_err());
        }
        assert!(!t.path().join("SDL3.dll").exists());
    }

    #[test]
    fn runtime_lock_prevents_concurrent_mutation_and_recovers_only_owned_staging() {
        let t = tempfile::tempdir().unwrap();
        let lease = lock(t.path()).unwrap();
        assert!(lock(t.path()).is_err());
        let orphan = stage_file(t.path()).unwrap().keep().unwrap();
        drop(orphan.0);
        let user_file = staging_dir(t.path()).unwrap().join("keep-user-data");
        fs::write(&user_file, "preserve").unwrap();
        drop(lease);
        let _lease = lock(t.path()).unwrap();
        assert!(!orphan.1.exists());
        assert_eq!(fs::read(user_file).unwrap(), b"preserve");
    }

    #[test]
    fn interrupted_recovery_preserves_external_changes_and_original_backup() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("SDL3.dll"), "original").unwrap();
        commit(
            t.path(),
            vec![replacement(t.path(), "SDL3.dll")],
            &AtomicBool::new(false),
        )
        .unwrap();
        let id = list(t.path()).unwrap().remove(0).id;
        let (dir, mut journal) = read(t.path(), &id).unwrap();
        journal.complete = false;
        record(&dir, &journal).unwrap();
        fs::write(t.path().join("SDL3.dll"), "external change").unwrap();
        assert!(recover(t.path()).is_err());
        assert_eq!(
            fs::read(t.path().join("SDL3.dll")).unwrap(),
            b"external change"
        );
        assert_eq!(fs::read(dir.join("0")).unwrap(), b"original");
    }
}
