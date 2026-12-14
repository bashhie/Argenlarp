//! Verified, bounded, on-demand runtime installer adapted from VODKA,
//! GPL-3.0-or-later. Argenlarp: restrict destinations and retain replaced files.
use crate::{
    config,
    packages::{Member, PACKAGES, Package, Source},
};
use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path},
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tempfile::NamedTempFile;

const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;
const MAX_MEMBER: u64 = 192 * 1024 * 1024;

pub fn installation_root(config: &crate::config::Config) -> Result<std::path::PathBuf> {
    let root = crate::process::runtime_dir(&config.paths.larp_exe)?;
    let resolved = config::writable_dir(&root)?;
    for dir in [
        &config.paths.game_dir,
        &config.paths.data_dir,
        &config.paths.cache_dir,
    ] {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let other = if dir.is_dir() {
            dir.canonicalize()?
        } else {
            config::writable_dir(dir)?
        };
        ensure!(
            !resolved.starts_with(&other),
            "Runtime library installation must be outside game, saves and cache folders"
        );
    }
    Ok(root)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum State {
    Verified,
    Installed,
    Missing,
}
#[derive(Serialize)]
pub struct Status {
    id: &'static str,
    title: &'static str,
    detail: &'static str,
    folder: &'static str,
    status: State,
    missing: Vec<&'static str>,
    mismatched: Vec<&'static str>,
    compatible: bool,
    compatibility: &'static str,
    source: &'static str,
    license: &'static str,
    members: Vec<(&'static str, &'static str)>,
    versions: Vec<(&'static str, String)>,
}
#[derive(Clone, Serialize)]
struct Progress<'a> {
    id: &'static str,
    message: &'a str,
    bytes: u64,
    total: Option<u64>,
}
fn progress(app: &AppHandle, package: &Package, message: &str, bytes: u64, total: Option<u64>) {
    let _ = app.emit(
        "runtime-progress",
        Progress {
            id: package.id,
            message,
            bytes,
            total,
        },
    );
}
pub(crate) fn hash(source: impl Read) -> Result<String> {
    let mut digest = Sha256::new();
    ensure!(
        std::io::copy(&mut source.take(MAX_DOWNLOAD + 1), &mut digest)? <= MAX_DOWNLOAD,
        "File exceeds download limit"
    );
    Ok(format!("{:x}", digest.finalize()))
}
fn verify(actual: &str, expected: &str, name: &str) -> Result<()> {
    ensure!(
        actual.eq_ignore_ascii_case(expected),
        "SHA-256 mismatch for {name}: expected {expected}, received {actual}"
    );
    Ok(())
}
fn status(root: &Path, p: &Package) -> Status {
    let mut missing = vec![];
    let mut mismatched = vec![];
    for m in p.members {
        let path = root.join(p.folder).join(m.name);
        if !path.is_file() {
            missing.push(m.name);
        } else if !File::open(path)
            .ok()
            .and_then(|f| hash(f).ok())
            .is_some_and(|h| h.eq_ignore_ascii_case(m.sha256))
        {
            mismatched.push(m.name);
        }
    }
    Status {
        id: p.id,
        title: p.title,
        detail: p.detail,
        folder: p.folder,
        status: if !missing.is_empty() {
            State::Missing
        } else if !mismatched.is_empty() {
            State::Installed
        } else {
            State::Verified
        },
        missing,
        mismatched,
        compatible: p.compatible,
        compatibility: p.compatibility,
        source: match p.source {
            Source::Files(url) | Source::Archive(url, _) => url,
        },
        license: match p.id {
            "agility" => {
                "Microsoft Direct3D 12 license; pinned LICENSE.txt is installed with the SDK."
            }
            "sdl" => "zlib license; pinned SDL3 license notice is installed in licenses/SDL3.txt.",
            "dlss" | "dlss-g" | "streamline" | "dlss-rr" => {
                "NVIDIA SDK distribution terms apply. Consult the exact publisher version at the source URL."
            }
            "fsr" => {
                "AMD FidelityFX SDK publisher license and notices apply. Consult the exact source revision below."
            }
            _ => {
                "Third-party publisher terms apply. Consult the source release and its license notices."
            }
        },
        members: p.members.iter().map(|m| (m.name, m.sha256)).collect(),
        versions: p
            .members
            .iter()
            .filter_map(|m| {
                crate::hardware::file_version(&root.join(p.folder).join(m.name))
                    .map(|version| (m.name, version))
            })
            .collect(),
    }
}
pub fn list(root: &Path) -> Vec<Status> {
    PACKAGES.iter().map(|p| status(root, p)).collect()
}
pub fn selected_dependencies(config: &crate::config::Config) -> Result<Vec<&'static str>> {
    let values = crate::settings::load(&crate::compatibility::settings_path(config)?)?;
    let mut ids = vec!["agility", "sdl"];
    match values.get("upscaler").map(String::as_str) {
        Some("dlss") => ids.push("dlss"),
        Some("fsr") => ids.push("fsr"),
        _ => {}
    }
    if values.get("frame_generation").is_some_and(|v| v != "off") {
        match values.get("frame_generator").map(String::as_str) {
            Some("dlss") => {
                ids.push("dlss");
                ids.push("streamline");
            }
            Some("fsr") => ids.push("fsr"),
            _ => {}
        }
    }
    if values.get("ray_reconstruction").is_some_and(|v| v == "on") {
        ids.extend(["dlss", "dlss-rr"]);
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}
pub fn validate_selected(config: &crate::config::Config) -> Result<()> {
    let root = config
        .paths
        .larp_exe
        .parent()
        .context("Runtime has no directory")?;
    for id in selected_dependencies(config)? {
        let package = lookup(id)?;
        let override_dir: &Path = match id {
            "dlss" | "dlss-rr" => &config.paths.dlss_dir,
            "fsr" => &config.paths.fsr_dir,
            "streamline" => &config.paths.streamline_dir,
            "sdl" => &config.paths.sdl_dir,
            _ => Path::new(""),
        };
        let directory = if override_dir.as_os_str().is_empty() {
            root.join(package.folder)
        } else {
            override_dir.to_owned()
        };
        for member in package.members {
            let file = directory.join(member.name);
            ensure!(
                file.is_file(),
                "Selected feature dependency is missing: {}. Use Runtimes to install the pinned {} package.",
                file.display(),
                package.title
            );
            verify(&hash(File::open(&file)?)?, member.sha256, member.name)?;
        }
    }
    Ok(())
}
fn lookup(id: &str) -> Result<&'static Package> {
    PACKAGES
        .iter()
        .find(|p| p.id == id)
        .context("Unknown runtime package")
}

pub(crate) fn destination(root: &Path, folder: &str, name: &str) -> Result<std::path::PathBuf> {
    for component in Path::new(folder)
        .components()
        .chain(Path::new(name).components())
    {
        ensure!(
            matches!(component, Component::Normal(_)),
            "Invalid package destination"
        );
    }
    let root = config::writable_dir(root)?;
    let destination = root.join(folder).join(name);
    let parent = config::writable_dir(destination.parent().context("Package has no parent")?)?;
    ensure!(
        parent.starts_with(&root),
        "Runtime folder junction escapes installation"
    );
    if destination.exists() {
        let meta = destination.symlink_metadata()?;
        ensure!(
            meta.is_file() && !meta.file_type().is_symlink(),
            "Runtime destination is not a regular file"
        );
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                meta.file_attributes() & 0x400 == 0,
                "Runtime destination is a reparse point"
            );
        }
    }
    Ok(destination)
}
fn stage(mut source: impl Read, root: &Path, member: &Member) -> Result<NamedTempFile> {
    let mut file = crate::runtime_transaction::stage_file(root)?;
    ensure!(
        std::io::copy(&mut source.by_ref().take(MAX_MEMBER + 1), &mut file)? <= MAX_MEMBER,
        "{} exceeds file limit",
        member.name
    );
    file.seek(SeekFrom::Start(0))?;
    verify(&hash(&mut file)?, member.sha256, member.name)?;
    file.as_file().sync_all()?;
    Ok(file)
}
type Staged<'a> = Vec<(&'a Member, NamedTempFile)>;
fn extract<'a>(
    mut source: impl Read + Seek,
    root: &Path,
    members: &[&'a Member],
    pin: Option<&str>,
) -> Result<Staged<'a>> {
    if let Some(pin) = pin {
        verify(&hash(&mut source)?, pin, "archive")?;
        source.seek(SeekFrom::Start(0))?;
    }
    let mut archive = zip::ZipArchive::new(source).context("Opening runtime archive")?;
    ensure!(
        archive.len() <= 4096,
        "Runtime archive has too many entries"
    );
    let mut names = std::collections::HashSet::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        ensure!(
            entry.enclosed_name().is_some() && !entry.name().contains('\\'),
            "Unsafe archive member path"
        );
        ensure!(
            names.insert(entry.name().to_owned()),
            "Duplicate archive member"
        );
        ensure!(
            entry.unix_mode().is_none_or(|m| m & 0o170000 != 0o120000),
            "Archive links are not supported"
        );
    }
    let expanded = members.iter().try_fold(0u64, |sum, member| -> Result<u64> {
        let size = archive.by_name(member.source)?.size();
        ensure!(size <= MAX_MEMBER, "{} exceeds file limit", member.name);
        sum.checked_add(size).context("Expanded runtime size overflow")
    })?;
    crate::disk_space::preflight(root, expanded)?;
    members
        .iter()
        .map(|m| {
            Ok((
                *m,
                stage(
                    archive
                        .by_name(m.source)
                        .with_context(|| format!("Missing archive member {}", m.source))?,
                    root,
                    m,
                )?,
            ))
        })
        .collect()
}
fn replacements(folder: &str, staged: Staged<'_>) -> Vec<crate::runtime_transaction::Replacement> {
    staged
        .into_iter()
        .map(|(m, file)| crate::runtime_transaction::Replacement {
            relative: Path::new(folder).join(m.name),
            file: Some(file),
        })
        .collect()
}
fn trusted_publisher(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some_and(|host| {
            matches!(
                host,
                "api.nuget.org"
                    | "globalcdn.nuget.org"
                    | "github.com"
                    | "raw.githubusercontent.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        })
}
fn download(
    app: &AppHandle,
    client: &Client,
    p: &Package,
    root: &Path,
    url: &str,
    cancel: &AtomicBool,
) -> Result<NamedTempFile> {
    crate::runtime_transaction::check_cancel(cancel)?;
    ensure!(
        trusted_publisher(&reqwest::Url::parse(url)?),
        "Untrusted runtime publisher URL"
    );
    let mut response = client
        .get(url)
        .send()
        .context("Downloading runtime")?
        .error_for_status()?;
    let total = response.content_length();
    ensure!(
        total.is_none_or(|n| n <= MAX_DOWNLOAD),
        "Download exceeds size limit"
    );
    crate::disk_space::preflight(root, total.unwrap_or(MAX_DOWNLOAD))?;
    let mut file = crate::runtime_transaction::stage_file(root)?;
    let mut buffer = [0; 128 * 1024];
    let mut bytes = 0;
    let mut last = Instant::now();
    progress(app, p, "Downloading", 0, total);
    loop {
        crate::runtime_transaction::check_cancel(cancel)?;
        let n = response.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        ensure!(bytes <= MAX_DOWNLOAD, "Download exceeds size limit");
        file.write_all(&buffer[..n])?;
        if last.elapsed() > Duration::from_millis(100) {
            progress(app, p, "Downloading", bytes, total);
            last = Instant::now();
        }
    }
    progress(app, p, "Verifying SHA-256", bytes, total);
    file.seek(SeekFrom::Start(0))?;
    Ok(file)
}
pub fn install(
    app: &AppHandle,
    root: &Path,
    cache: &Path,
    id: Option<&str>,
    cancel: &AtomicBool,
) -> Result<()> {
    let _lease = crate::runtime_transaction::lock(root)?;
    let _cache_lease = crate::package_cache::lock(cache)?;
    config::writable_dir(root)?;
    crate::runtime_transaction::recover(root)?;
    let client = Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || !trusted_publisher(attempt.url()) {
                attempt.error("Untrusted runtime download redirect")
            } else {
                attempt.follow()
            }
        }))
        .connect_timeout(Duration::from_secs(15))
        // Blocking reads observe cancellation between chunks. Bound stalled
        // requests too; a slow/failed transfer never modifies installed files.
        .timeout(Duration::from_secs(60))
        .user_agent("Argenlarp-Desktop/0.1")
        .build()?;
    let packages: Vec<_> = if let Some(id) = id {
        vec![lookup(id)?]
    } else {
        PACKAGES
            .iter()
            .filter(|p| p.compatible && status(root, p).status == State::Missing)
            .collect()
    };
    let mut all = vec![];
    for p in &packages {
        crate::runtime_transaction::check_cancel(cancel)?;
        ensure!(p.compatible, "{}", p.compatibility);
        if status(root, p).status == State::Verified {
            continue;
        }
        for m in p.members {
            destination(root, p.folder, m.name)?;
        }
        let mut staged = vec![];
        let mut missing = vec![];
        for m in p.members {
            let installed = root.join(p.folder).join(m.name);
            if File::open(&installed)
                .ok()
                .and_then(|f| hash(f).ok())
                .is_some_and(|h| h.eq_ignore_ascii_case(m.sha256))
            {
                continue;
            }
            if let Some(file) = crate::package_cache::open(cache, m)? {
                progress(app, p, "Reusing SHA-256 verified package cache", 0, None);
                staged.push((m, stage(file, root, m)?));
            } else {
                missing.push(m);
            }
        }
        if !missing.is_empty() {
            match p.source {
                Source::Files(base) => {
                    for m in &missing {
                        let f = download(
                            app,
                            &client,
                            p,
                            cache,
                            &format!("{base}/{}", m.source),
                            cancel,
                        )?;
                        crate::package_cache::store(cache, m, stage(f, cache, m)?)?;
                    }
                }
                Source::Archive(url, pin) => {
                    // Shared archives (e.g. NGX/Streamline) are downloaded and
                    // extracted once. Retain the union of pinned catalog members,
                    // deduplicated by content, and discard the bulky archive.
                    let mut seen = std::collections::HashSet::new();
                    let members: Vec<_> = PACKAGES.iter()
                        .filter(|other| matches!(other.source, Source::Archive(other_url, _) if url == other_url))
                        .flat_map(|other| other.members)
                        .filter(|member| seen.insert(member.sha256))
                        .collect();
                    let f = download(app, &client, p, cache, url, cancel)?;
                    for (member, file) in extract(f, cache, &members, pin)? {
                        crate::package_cache::store(cache, member, file)?;
                    }
                }
            }
            for member in missing {
                crate::runtime_transaction::check_cancel(cancel)?;
                let file = crate::package_cache::open(cache, member)?
                    .context("Verified package cache entry missing")?;
                staged.push((member, stage(file, root, member)?));
            }
        }
        all.extend(replacements(p.folder, staged));
    }
    crate::runtime_transaction::commit(root, all, cancel)?;
    for p in packages {
        ensure!(
            status(root, p).status == State::Verified,
            "Installed package failed verification"
        );
        progress(app, p, "Installed and SHA-256 verified", 0, None);
    }
    Ok(())
}
pub fn import(root: &Path, cache: &Path, id: &str, files: &[std::path::PathBuf]) -> Result<()> {
    let _lease = crate::runtime_transaction::lock(root)?;
    let _cache_lease = crate::package_cache::lock(cache)?;
    let p = lookup(id)?;
    ensure!(p.compatible, "{}", p.compatibility);
    ensure!(
        !files.is_empty() && files.len() <= 32,
        "Select 1–32 runtime files"
    );
    config::writable_dir(root)?;
    crate::runtime_transaction::recover(root)?;
    let mut staged = vec![];
    for path in files {
        let mut f = File::open(path)?;
        let actual = hash(&mut f)?;
        f.seek(SeekFrom::Start(0))?;
        if let Some(member) = p
            .members
            .iter()
            .find(|m| actual.eq_ignore_ascii_case(m.sha256))
        {
            crate::package_cache::store(cache, member, stage(f, cache, member)?)?;
            staged.push((
                member,
                stage(
                    crate::package_cache::open(cache, member)?
                        .context("Verified import unavailable")?,
                    root,
                    member,
                )?,
            ));
        } else if let Source::Archive(_, pin) = p.source {
            let members: Vec<_> = p.members.iter().collect();
            for (member, file) in extract(f, cache, &members, pin)? {
                crate::package_cache::store(cache, member, file)?;
                staged.push((
                    member,
                    stage(
                        crate::package_cache::open(cache, member)?
                            .context("Verified import unavailable")?,
                        root,
                        member,
                    )?,
                ));
            }
        } else {
            anyhow::bail!("File does not match a verified {} member", p.title);
        }
    }
    crate::runtime_transaction::commit(
        root,
        replacements(p.folder, staged),
        &AtomicBool::new(false),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    const SAMPLE: Member = Member {
        name: "SDL3.dll",
        source: "sample.dll",
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };
    #[test]
    fn invalid_hash_never_replaces_file_and_valid_replacement_keeps_backup() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join(SAMPLE.name), "original").unwrap();
        assert!(stage(&b"modified"[..], t.path(), &SAMPLE).is_err());
        assert_eq!(fs::read(t.path().join(SAMPLE.name)).unwrap(), b"original");
        let f = stage(&b"abc"[..], t.path(), &SAMPLE).unwrap();
        crate::runtime_transaction::commit(
            t.path(),
            replacements("", vec![(&SAMPLE, f)]),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(fs::read(t.path().join(SAMPLE.name)).unwrap(), b"abc");
        let id = crate::runtime_transaction::list(t.path())
            .unwrap()
            .remove(0)
            .id;
        crate::runtime_transaction::restore(t.path(), &id).unwrap();
        assert_eq!(fs::read(t.path().join(SAMPLE.name)).unwrap(), b"original");
    }
    #[test]
    fn package_catalog_paths_pins_and_unknown_ids_are_validated() {
        let t = tempfile::tempdir().unwrap();
        for p in PACKAGES {
            for m in p.members {
                assert!(destination(t.path(), p.folder, m.name).is_ok());
                assert_eq!(m.sha256.len(), 64);
                assert!(m.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
        assert!(lookup("../fake").is_err());
        assert!(destination(t.path(), "", "../escape.dll").is_err());
        assert!(destination(t.path(), "C:/escape", "file.dll").is_err());
        assert!(!trusted_publisher(
            &reqwest::Url::parse("http://github.com/file").unwrap()
        ));
        assert!(!trusted_publisher(
            &reqwest::Url::parse("https://github.com.evil.invalid/file").unwrap()
        ));
        for p in PACKAGES {
            let url = match p.source {
                Source::Files(url) | Source::Archive(url, _) => url,
            };
            assert!(trusted_publisher(&reqwest::Url::parse(url).unwrap()));
        }
    }
    #[test]
    fn unsafe_archives_and_unverified_imports_leave_existing_runtime_intact() {
        use std::io::Cursor;
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("SDL3.dll"), "original").unwrap();
        for name in ["../escape.dll", "C:/escape.dll", "nested\\escape.dll"] {
            let mut archive = zip::ZipWriter::new(Cursor::new(vec![]));
            archive
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(b"abc").unwrap();
            let bytes = archive.finish().unwrap();
            assert!(extract(bytes, t.path(), &[&SAMPLE], None).is_err());
        }
        let source = t.path().join("arbitrary.exe");
        fs::write(&source, "untrusted").unwrap();
        assert!(import(t.path(), &t.path().join("packages"), "sdl", &[source]).is_err());
        assert_eq!(fs::read(t.path().join("SDL3.dll")).unwrap(), b"original");
        assert!(!t.path().parent().unwrap().join("escape.dll").exists());
    }
}
