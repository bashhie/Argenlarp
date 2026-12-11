//! One verified content store per launcher home, shared by selected runtimes.
//! Archives are transient; retain only catalogued, hash-verified members.
use crate::{packages::Member, runtime_install, runtime_transaction};
use anyhow::Result;
use std::{
    fs::File,
    io::{Seek, SeekFrom},
    path::Path,
};
use tempfile::NamedTempFile;

pub fn open(cache: &Path, member: &Member) -> Result<Option<File>> {
    let path = runtime_install::destination(cache, "", &member.sha256.to_ascii_lowercase())?;
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    // Never trust a filename, timestamp, or a previous validation after another
    // process could have changed the bytes. Corrupt entries are replaced only
    // after a newly supplied artifact has passed verification.
    if !runtime_install::hash(&mut file)?.eq_ignore_ascii_case(member.sha256) {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(0))?;
    Ok(Some(file))
}

pub fn store(cache: &Path, member: &Member, mut file: NamedTempFile) -> Result<()> {
    if open(cache, member)?.is_some() {
        return Ok(());
    }
    file.seek(SeekFrom::Start(0))?;
    anyhow::ensure!(
        runtime_install::hash(&mut file)?.eq_ignore_ascii_case(member.sha256),
        "Unverified package cache content"
    );
    let destination = runtime_install::destination(cache, "", &member.sha256.to_ascii_lowercase())?;
    // Staging and the store share a volume; publish the verified file by rename.
    file.as_file().sync_all()?;
    file.persist(destination)?;
    Ok(())
}

pub fn lock(cache: &Path) -> Result<File> {
    std::fs::create_dir_all(cache)?;
    runtime_transaction::lock(cache)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    const MEMBER: Member = Member {
        name: "sample.dll",
        source: "sample.dll",
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };
    #[test]
    fn reuses_verified_content_and_recovers_corruption_without_duplicate_entries() {
        let temp = tempfile::tempdir().unwrap();
        let _lock = lock(temp.path()).unwrap();
        assert!(open(temp.path(), &MEMBER).unwrap().is_none());
        let publish = || {
            let mut file = runtime_transaction::stage_file(temp.path()).unwrap();
            file.write_all(b"abc").unwrap();
            store(temp.path(), &MEMBER, file).unwrap();
        };
        publish();
        let path = temp.path().join(MEMBER.sha256);
        let stamp = std::fs::metadata(&path).unwrap().modified().unwrap();
        publish();
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), stamp);
        std::fs::write(&path, b"corrupt").unwrap();
        assert!(open(temp.path(), &MEMBER).unwrap().is_none());
        publish();
        assert!(open(temp.path(), &MEMBER).unwrap().is_some());
        assert_eq!(std::fs::read(path).unwrap(), b"abc");
        assert_eq!(
            std::fs::read_dir(temp.path())
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().len() == 64)
                .count(),
            1
        );
    }
}
