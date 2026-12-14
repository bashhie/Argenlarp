//! Preserve every full log segment before resetting the live diagnostics file.
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn digest(path: &Path) -> Result<(u64, Vec<u8>)> {
    let mut source = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    let mut bytes = 0;
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        bytes += count as u64;
    }
    Ok((bytes, hash.finalize().to_vec()))
}

fn archive_path(directory: &Path, attempt: u32, stamp: u128) -> PathBuf {
    if attempt == 0 {
        // Preserve the diagnostics contract for the first segment, but never
        // replace it during later rotations or launcher sessions.
        directory.join("previous-launch.log")
    } else {
        directory.join(format!("previous-launch-{stamp}-{}-{attempt}.log", std::process::id()))
    }
}

pub fn rotate(file: &mut File, base: &Path) -> Result<PathBuf> {
    file.flush()?;
    let source = base.join("logs/launcher.log");
    let expected = digest(&source).context("Hash live launcher diagnostics before rotation")?;
    ensure!(file.metadata()?.len() == expected.0, "Live log changed before rotation");
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let directory = base.join("logs");
    // create_new makes a collision harmless, including between processes.
    for attempt in 0..128 {
        let path = archive_path(&directory, attempt, stamp);
        let mut archive = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(archive) => archive,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error).context("Create retained launcher diagnostics segment"),
        };
        let copied = std::io::copy(&mut File::open(&source)?, &mut archive)?;
        archive.flush()?;
        archive.sync_all()?;
        drop(archive);
        ensure!(copied == expected.0 && digest(&path)? == expected,
            "Retained launcher diagnostics failed readback; live log remains intact");
        ensure!(digest(&source)? == expected && file.metadata()?.len() == expected.0,
            "Live diagnostics changed during rotation; both segments remain intact");
        // Truncation is safe only after the complete archive is durable and
        // independently verified. Every error above leaves the live log intact.
        file.set_len(0)?;
        file.sync_all()?;
        return Ok(path);
    }
    anyhow::bail!("Could not reserve a diagnostics archive name; live log remains intact")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn live(base: &Path) -> File {
        OpenOptions::new().create(true).write(true).truncate(false)
            .open(base.join("logs/launcher.log")).unwrap()
    }

    #[test]
    fn every_rotation_preserves_all_previous_segments_byte_for_byte() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("logs")).unwrap();
        let mut file = live(root.path());
        let mut retained = Vec::new();
        for value in 0..4 {
            let bytes = vec![value; 65539];
            fs::write(root.path().join("logs/launcher.log"), &bytes).unwrap();
            let archived = rotate(&mut file, root.path()).unwrap();
            assert!(!retained.iter().any(|(path, _)| path == &archived));
            retained.push((archived, bytes));
            assert_eq!(file.metadata().unwrap().len(), 0);
            for (path, expected) in &retained {
                assert_eq!(&fs::read(path).unwrap(), expected);
            }
        }
        assert_eq!(retained[0].0, root.path().join("logs/previous-launch.log"));
    }

    #[test]
    fn prior_archive_from_another_session_is_never_overwritten() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("logs")).unwrap();
        let previous = root.path().join("logs/previous-launch.log");
        fs::write(&previous, b"prior session evidence").unwrap();
        fs::write(root.path().join("logs/launcher.log"), b"new evidence").unwrap();
        let archive = rotate(&mut live(root.path()), root.path()).unwrap();
        assert_ne!(archive, previous);
        assert_eq!(fs::read(previous).unwrap(), b"prior session evidence");
        assert_eq!(fs::read(archive).unwrap(), b"new evidence");
    }

    #[test]
    fn failure_before_archive_creation_cannot_truncate_the_live_log() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("logs")).unwrap();
        let path = root.path().join("logs/launcher.log");
        fs::write(&path, b"unmodified evidence").unwrap();
        let mut file = live(root.path());
        assert!(rotate(&mut file, &root.path().join("missing")).is_err());
        assert_eq!(fs::read(path).unwrap(), b"unmodified evidence");
    }
}
