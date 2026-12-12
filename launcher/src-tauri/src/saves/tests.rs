use super::*;

fn target(root: &Path) -> Target {
    Target {
        parent: root.join("7952987A"),
        title_id: "7952987A".into(),
    }
}

fn seed(target: &Target, data: &[u8]) {
    let dir = target
        .saves()
        .join("0009000000000001/service/slot~6a771618f6fe31d1/v1");
    fs::create_dir_all(&dir).unwrap();
    let mut manifest = Vec::new();
    for s in ["slot", "Slot one", "blob"] {
        manifest.extend_from_slice(&(s.len() as u32).to_le_bytes());
        manifest.extend_from_slice(s.as_bytes());
    }
    fs::write(dir.join("manifest"), manifest).unwrap();
    fs::write(dir.join("0"), data).unwrap();
}

fn archive(root: &Path) -> (Target, PathBuf) {
    let target = target(root);
    seed(&target, b"exported save");
    let path = root.join("backup.zip");
    export_at(&target, &path).unwrap();
    (target, path)
}

#[test]
fn valid_export_preview_import_preserves_previous_saves() {
    let temp = tempfile::tempdir().unwrap();
    let (target, path) = archive(temp.path());
    seed(&target, b"previous save");
    let preview = preview_at(&target, &path).unwrap();
    assert!(preview.supported);
    assert_eq!(preview.existing_files, 2);
    assert_eq!(preview.files.len(), 2);
    let before = walk(&target.saves()).unwrap();
    assert!(
        import_at(
            &target,
            &path,
            &preview.archive_sha256,
            &preview.target_revision,
            false,
            |_| Ok(())
        )
        .is_err()
    );
    assert_eq!(walk(&target.saves()).unwrap(), before);
    let imported = import_at(
        &target,
        &path,
        &preview.archive_sha256,
        &preview.target_revision,
        true,
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(walk(&imported.backup.join("original")).unwrap(), before);
    assert_eq!(walk(&target.saves()).unwrap(), sorted(preview.files));
    assert!(!target.parent.join(JOURNAL).exists());
    assert!(
        export_at(&target, &path).is_err(),
        "never overwrite an export"
    );
}

#[test]
fn failures_at_each_swap_boundary_restore_original_data() {
    for failure in ["after-staging", "after-backup", "after-install"] {
        let temp = tempfile::tempdir().unwrap();
        let (target, path) = archive(temp.path());
        seed(&target, b"keep this original");
        let before = walk(&target.saves()).unwrap();
        let preview = preview_at(&target, &path).unwrap();
        assert!(
            import_at(
                &target,
                &path,
                &preview.archive_sha256,
                &preview.target_revision,
                true,
                |phase| {
                    ensure!(phase != failure, "injected interruption");
                    Ok(())
                }
            )
            .is_err()
        );
        assert_eq!(walk(&target.saves()).unwrap(), before);
        assert!(!target.parent.join(JOURNAL).exists());
        recover_at(&target).unwrap(); // recovery is idempotent
    }
}

#[test]
fn crash_journal_restores_original_and_retains_interrupted_new_tree() {
    let temp = tempfile::tempdir().unwrap();
    let (target, _) = archive(temp.path());
    let before = walk(&target.saves()).unwrap();
    let backup = target.parent.join(BACKUPS).join("123-456");
    fs::create_dir_all(&backup).unwrap();
    fs::rename(target.saves(), backup.join("original")).unwrap();
    seed(&target, b"incomplete replacement");
    settings::atomic_write(
        &target.parent.join(JOURNAL),
        &serde_json::to_vec(&Journal {
            id: "123-456".into(),
            had_original: true,
        })
        .unwrap(),
    )
    .unwrap();
    recover_at(&target).unwrap();
    assert_eq!(walk(&target.saves()).unwrap(), before);
    assert!(backup.join("interrupted-new").is_dir());
    assert!(backup.join("recovered.json").is_file());
}

#[test]
fn changed_archive_and_changed_destination_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let (target, path) = archive(temp.path());
    let preview = preview_at(&target, &path).unwrap();
    seed(&target, b"external modification");
    assert!(
        import_at(
            &target,
            &path,
            &preview.archive_sha256,
            &preview.target_revision,
            true,
            |_| Ok(())
        )
        .is_err()
    );
    let preview = preview_at(&target, &path).unwrap();
    assert!(
        import_at(
            &target,
            &path,
            "changed",
            &preview.target_revision,
            true,
            |_| Ok(())
        )
        .is_err()
    );
}

fn raw_zip(path: &Path, members: &[(&str, &[u8])]) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    for (name, data) in members {
        zip.start_file(
            *name,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn rejects_windows_aliases_traversal_archives_and_script_paths() {
    for name in [
        "../x",
        "/x",
        "C:/x",
        "C:x",
        "//host/share",
        "a\\b",
        "a//b",
        "a/../b",
        "a/CON",
        "a/com1.dat",
        "a/NUL",
        "a/x.",
        "a/x ",
        "a/x.exe",
        "a/x.zip",
        "a/é",
        "a/\u{0}",
    ] {
        assert!(valid_path(name).is_err(), "{name:?}");
    }
    assert!(valid_path("0009000000000001/service/slot~0123456789abcdef/v1/manifest").is_ok());
}

#[test]
fn missing_manifest_is_preview_only_and_case_duplicates_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let target = target(temp.path());
    let path = temp.path().join("legacy.zip");
    raw_zip(&path, &[("save.dat", b"legacy")]);
    assert!(preview_at(&target, &path).is_err());
    let duplicate = temp.path().join("duplicate.zip");
    raw_zip(&duplicate, &[("save.dat", b"one"), ("SAVE.dat", b"two")]);
    assert!(open_archive(&duplicate).is_err());
    let traversal = temp.path().join("traversal.zip");
    raw_zip(&traversal, &[("../escape", b"no")]);
    assert!(open_archive(&traversal).is_err());
}

#[test]
fn truncated_crc_corrupt_and_checksum_mismatch_archives_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let (target, path) = archive(temp.path());
    let bytes = fs::read(&path).unwrap();
    let truncated = temp.path().join("truncated.zip");
    fs::write(&truncated, &bytes[..bytes.len() - 8]).unwrap();
    assert!(open_archive(&truncated).is_err());
    let corrupt = temp.path().join("corrupt.zip");
    let mut changed = bytes;
    let pos = changed
        .windows(b"exported save".len())
        .position(|s| s == b"exported save")
        .unwrap();
    changed[pos] ^= 1;
    fs::write(&corrupt, changed).unwrap();
    assert!(preview_at(&target, &corrupt).is_err());
    let (mut zip, _) = open_archive(&path).unwrap();
    let mut manifest = manifest(&mut zip, &target.title_id).unwrap();
    manifest.files[0].sha256 = "0".repeat(64);
    assert!(transfer(&mut zip, &manifest, None).is_err());
}

#[test]
fn corrupt_container_manifest_never_replaces_live_saves() {
    let temp = tempfile::tempdir().unwrap();
    let (target, path) = archive(temp.path());
    let (mut zip, _) = open_archive(&path).unwrap();
    let mut manifest = manifest(&mut zip, &target.title_id).unwrap();
    let broken = b"torn";
    let entry = manifest
        .files
        .iter_mut()
        .find(|e| e.path.ends_with("/manifest"))
        .unwrap();
    entry.bytes = broken.len() as u64;
    entry.sha256 = sha256(broken.as_slice()).unwrap();
    let bad = temp.path().join("bad-container.zip");
    let json = serde_json::to_vec(&manifest).unwrap();
    let owned: Vec<(String, Vec<u8>)> = manifest
        .files
        .iter()
        .map(|e| {
            (
                format!("{PREFIX}saves/{}", e.path),
                if e.path.ends_with("/manifest") {
                    broken.to_vec()
                } else {
                    b"exported save".to_vec()
                },
            )
        })
        .collect();
    let mut members = vec![(MANIFEST, json.as_slice())];
    members.extend(owned.iter().map(|(p, d)| (p.as_str(), d.as_slice())));
    raw_zip(&bad, &members);
    let before = walk(&target.saves()).unwrap();
    assert!(preview_at(&target, &bad).is_err());
    assert_eq!(walk(&target.saves()).unwrap(), before);
}

#[test]
fn decompression_bombs_and_links_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("bomb.zip");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    zip.start_file(
        "save.dat",
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
    )
    .unwrap();
    zip.write_all(&vec![0u8; 2 << 20]).unwrap();
    zip.finish().unwrap();
    assert!(open_archive(&path).is_err());
    let link = temp.path().join("link.zip");
    let mut zip = ZipWriter::new(File::create(&link).unwrap());
    zip.add_symlink("save.dat", "outside", SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    assert!(open_archive(&link).is_err());
}

#[test]
fn native_xgamesave_zip_is_importable_without_a_launcher_manifest() {
    let temp = tempfile::tempdir().unwrap();
    let (target, _) = archive(temp.path());
    let files = walk(&target.saves()).unwrap();
    let native = temp.path().join("native saves.zip");
    let owned: Vec<_> = files
        .iter()
        .map(|entry| {
            (
                format!("7952987A/saves/{}", entry.path),
                fs::read(target.saves().join(&entry.path)).unwrap(),
            )
        })
        .collect();
    raw_zip(
        &native,
        &owned
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect::<Vec<_>>(),
    );
    let preview = preview_at(&target, &native).unwrap();
    assert!(
        preview.supported,
        "Native runtime saves cannot be imported: {:?}",
        preview.reason
    );
    let source_bytes = fs::read(&native).unwrap();
    seed(&target, b"older live save");
    let preview = preview_at(&target, &native).unwrap();
    let imported = import_at(
        &target,
        &native,
        &preview.archive_sha256,
        &preview.target_revision,
        true,
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(walk(&target.saves()).unwrap(), files);
    assert_eq!(fs::read(native).unwrap(), source_bytes);
    assert!(imported.backup.join("original").is_dir());
}

#[test]
fn container_folder_must_match_the_runtime_name_hash() {
    let temp = tempfile::tempdir().unwrap();
    let target = target(temp.path());
    seed(&target, b"fixture");
    let provider = target.saves().join("0009000000000001/service");
    fs::rename(
        provider.join("slot~6a771618f6fe31d1"),
        provider.join("slot~0123456789abcdef"),
    )
    .unwrap();
    let files = walk(&target.saves()).unwrap();
    assert!(
        validate_containers(&target.saves(), &files).is_err(),
        "The runtime ignores this incorrectly hashed container, but the launcher accepts it"
    );
}

#[test]
fn folder_import_handles_unicode_spaces_and_long_windows_paths_without_touching_source() {
    let temp = tempfile::tempdir().unwrap();
    let mut source_base = temp.path().join("Partidas de José 日本語");
    for _ in 0..5 {
        source_base = source_base.join("a long source directory with spaces 1234567890");
    }
    let source = target(&source_base);
    seed(&source, b"source stays intact");
    let destination = target(&temp.path().join("destination"));
    seed(&destination, b"previous save");
    let original = walk(&source.saves()).unwrap();
    let preview = preview_at(&destination, &source.parent).unwrap();
    assert_eq!(preview.source_format, "XGameSave folder");
    let imported = import_at(
        &destination,
        &source.parent,
        &preview.archive_sha256,
        &preview.target_revision,
        true,
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(walk(&source.saves()).unwrap(), original);
    assert_eq!(walk(&destination.saves()).unwrap(), original);
    assert_ne!(walk(&imported.backup.join("original")).unwrap(), original);
    assert!(
        preview_at(&destination, &destination.saves()).is_err(),
        "Self-import must not move the source"
    );
    let duplicate = preview_at(&destination, &source.parent).unwrap();
    assert!(
        import_at(
            &destination,
            &source.parent,
            &duplicate.archive_sha256,
            &duplicate.target_revision,
            false,
            |_| Ok(())
        )
        .is_err()
    );
    assert_eq!(walk(&destination.saves()).unwrap(), original);
}

#[test]
fn pending_recovery_is_explicit_and_never_triggered_by_another_import() {
    let temp = tempfile::tempdir().unwrap();
    let (target, archive) = archive(temp.path());
    let journal = target.parent.join(JOURNAL);
    fs::write(&journal, b"retain this pending journal").unwrap();
    assert!(import_at(&target, &archive, "", "", true, |_| Ok(())).is_err());
    assert_eq!(fs::read(journal).unwrap(), b"retain this pending journal");
}

#[cfg(windows)]
#[test]
fn windows_sharing_denial_preserves_original_and_reports_the_source_path() {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = tempfile::tempdir().unwrap();
    let (target, archive) = archive(temp.path());
    let before = walk(&target.saves()).unwrap();
    let original_archive = fs::read(&archive).unwrap();
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&archive)
        .unwrap();
    let error = format!("{:#}", preview_at(&target, &archive).err().unwrap());
    assert!(
        error.contains("cannot be opened") && error.contains("backup.zip"),
        "{error}"
    );
    drop(lock);
    assert_eq!(walk(&target.saves()).unwrap(), before);
    assert_eq!(fs::read(archive).unwrap(), original_archive);
}

#[cfg(windows)]
#[test]
fn windows_acl_write_denial_never_changes_live_saves_or_import_source() {
    use std::process::Command;
    let temp = tempfile::tempdir().unwrap();
    let (target, archive) = archive(temp.path());
    let preview = preview_at(&target, &archive).unwrap();
    let before = walk(&target.saves()).unwrap();
    let source = fs::read(&archive).unwrap();
    let backups = target.parent.join(BACKUPS);
    fs::create_dir(&backups).unwrap();
    let who = Command::new("whoami").output().unwrap();
    assert!(who.status.success());
    let user = String::from_utf8(who.stdout).unwrap().trim().to_owned();
    struct RestoreAcl(PathBuf, String);
    impl Drop for RestoreAcl {
        fn drop(&mut self) {
            let status = Command::new("icacls")
                .arg(&self.0)
                .args(["/remove:d", &self.1])
                .output()
                .unwrap();
            assert!(
                status.status.success(),
                "Restore the disposable test directory ACL"
            );
        }
    }
    let denied = Command::new("icacls")
        .arg(&backups)
        .args(["/deny", &format!("{user}:(OI)(CI)(W)")])
        .output()
        .unwrap();
    assert!(
        denied.status.success(),
        "{}",
        String::from_utf8_lossy(&denied.stderr)
    );
    let restore = RestoreAcl(backups, user);
    let result = import_at(
        &target,
        &archive,
        &preview.archive_sha256,
        &preview.target_revision,
        true,
        |_| Ok(()),
    );
    drop(restore);
    assert!(
        result.is_err(),
        "Actual Windows ACL denial must reject the import"
    );
    assert_eq!(walk(&target.saves()).unwrap(), before);
    assert_eq!(fs::read(archive).unwrap(), source);
    assert!(!target.parent.join(JOURNAL).exists());
}
