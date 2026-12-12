//! Versioned XGameSave archives and recoverable whole-save-directory swaps.
//! No ZipArchive extraction API is used: every member is a newly created file.
use crate::{compatibility, config::Config, history, settings};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[path = "../../../crates/larp-core/src/save_session.rs"]
pub(crate) mod session;

const PREFIX: &str = "ArgenLARP-Save-Backup/";
const MANIFEST: &str = "ArgenLARP-Save-Backup/manifest.json";
const MAX_FILES: usize = 4096;
const MAX_FILE: u64 = 256 << 20;
const MAX_TOTAL: u64 = 512 << 20;
const MAX_ARCHIVE: u64 = MAX_TOTAL + (8 << 20);
const MAX_MANIFEST: u64 = 1 << 20;
const JOURNAL: &str = ".argenlarp-save-transaction.json";
const BACKUPS: &str = ".argenlarp-save-backups";

pub fn ensure_no_legacy_game() -> Result<()> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::*;
        // Older runtimes do not hold the save-session lock. Refuse save tools
        // while any known core is open; never terminate any of these processes.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
            let checked = (|| {
                let mut entry = PROCESSENTRY32W {
                    dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                    ..Default::default()
                };
                let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
                while more {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name =
                        String::from_utf16_lossy(&entry.szExeFile[..end]).to_ascii_lowercase();
                    ensure!(
                        !["argenlarp.exe", "larp.exe", "vodka.exe"].contains(&name.as_str()),
                        "Close the running {name} process before managing saves"
                    );
                    more = Process32NextW(snapshot, &mut entry).is_ok();
                }
                Ok(())
            })();
            let _ = CloseHandle(snapshot);
            checked?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    format: String,
    schema_version: u32,
    integration: String,
    runtime_version: String,
    title_id: String,
    exported_at: u64,
    files: Vec<Entry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub supported: bool,
    pub reason: Option<String>,
    pub title_id: String,
    pub destination: PathBuf,
    pub archive_sha256: String,
    pub target_revision: String,
    pub existing_files: usize,
    pub files: Vec<Entry>,
    pub bytes: u64,
    pub profiles: Vec<String>,
    pub source_format: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub destination: PathBuf,
    pub backup: PathBuf,
    pub files: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub title_id: String,
    pub destination: PathBuf,
    pub files: Vec<Entry>,
    pub containers: Vec<String>,
    pub recovery_required: bool,
}

pub fn list(config: &Config) -> Result<Listing> {
    let target = Target::from_config(config)?;
    let _lock = target.lock()?;
    let recovery_required = target.parent.join(JOURNAL).exists();
    let files = walk(&target.saves()).context("Reading installed saves")?;
    let mut containers: Vec<_> = files
        .iter()
        .map(|entry| entry.path.split('/').take(3).collect::<Vec<_>>().join("/"))
        .collect();
    containers.sort();
    containers.dedup();
    Ok(Listing {
        title_id: target.title_id,
        destination: target.parent.join("saves"),
        files,
        containers,
        recovery_required,
    })
}

struct Target {
    parent: PathBuf,
    title_id: String,
}

impl Target {
    fn from_config(config: &Config) -> Result<Self> {
        config.validate()?;
        config.validate_data_paths()?;
        let path = compatibility::settings_path(config)?;
        let parent = path
            .parent()
            .context("No title data directory")?
            .to_path_buf();
        let title_id = parent
            .file_name()
            .and_then(|s| s.to_str())
            .context("Invalid title ID")?
            .to_owned();
        ensure!(
            title_id.len() == 8
                && title_id != "00000000"
                && title_id.bytes().all(|b| b.is_ascii_hexdigit()),
            "Select a game with a valid MicrosoftGame.config TitleId before managing saves"
        );
        no_links(&parent)?;
        Ok(Self { parent, title_id })
    }
    fn saves(&self) -> PathBuf {
        self.parent.join("saves")
    }
    fn lock(&self) -> Result<File> {
        session::acquire(&self.parent).context("Close the game before importing or exporting saves")
    }
}

fn no_links(path: &Path) -> Result<()> {
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) => {
                let mut linked = meta.file_type().is_symlink();
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    linked |= meta.file_attributes() & 0x400 != 0;
                }
                ensure!(
                    !linked,
                    "Links/reparse points are not supported in save paths: {}",
                    ancestor.display()
                );
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

fn regular(path: &Path) -> Result<()> {
    no_links(path)?;
    ensure!(
        fs::symlink_metadata(path)?.is_file(),
        "Not a regular file: {}",
        path.display()
    );
    Ok(())
}

fn read_locked(path: &Path) -> Result<File> {
    regular(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    options.open(path).with_context(|| {
        format!(
            "File is being written or cannot be opened: {}",
            path.display()
        )
    })
}

fn sha256(mut input: impl Read) -> Result<String> {
    let mut hash = Sha256::new();
    let mut bytes = [0u8; 65536];
    loop {
        let n = input.read(&mut bytes)?;
        if n == 0 {
            break;
        }
        hash.update(&bytes[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn valid_path(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name.len() <= 600
            && !name.contains(['\\', ':'])
            && !name.starts_with('/'),
        "Unsafe save archive path"
    );
    for part in name.split('/') {
        ensure!(
            !part.is_empty()
                && part != "."
                && part != ".."
                && part.len() <= 180
                && !part.ends_with(['.', ' '])
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-%~".contains(&b)),
            "Unsupported save path component: {part}"
        );
        let stem = part.split('.').next().unwrap().to_ascii_uppercase();
        ensure!(
            !["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
                && !(stem.len() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && matches!(stem.as_bytes()[3], b'1'..=b'9')),
            "Reserved Windows path component"
        );
        let ext = part.rsplit('.').next().unwrap().to_ascii_lowercase();
        ensure!(
            ![
                "zip", "7z", "rar", "exe", "dll", "com", "bat", "cmd", "ps1", "vbs", "lnk", "url"
            ]
            .contains(&ext.as_str()),
            "Archives, executables and scripts do not belong in save backups"
        );
    }
    Ok(())
}

fn walk(root: &Path) -> Result<Vec<Entry>> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    no_links(root)?;
    ensure!(root.is_dir(), "Save destination is not a directory");
    let mut pending = vec![(root.to_path_buf(), 0usize)];
    let mut found = Vec::new();
    let mut total = 0u64;
    let mut nodes = 0;
    while let Some((dir, depth)) = pending.pop() {
        ensure!(depth <= 12, "Save tree exceeds maximum nesting");
        for item in fs::read_dir(dir)? {
            nodes += 1;
            ensure!(
                nodes <= MAX_FILES * 3,
                "Save tree has too many directories/files"
            );
            let path = item?.path();
            no_links(&path)?;
            let meta = fs::symlink_metadata(&path)?;
            if meta.is_dir() {
                pending.push((path, depth + 1));
                continue;
            }
            ensure!(
                meta.is_file() && meta.len() <= MAX_FILE && found.len() < MAX_FILES,
                "Unsupported or oversized save file"
            );
            total = total
                .checked_add(meta.len())
                .context("Save size overflow")?;
            ensure!(total <= MAX_TOTAL, "Save tree exceeds 512 MiB");
            let rel = path
                .strip_prefix(root)?
                .to_str()
                .context("Save path is not UTF-8")?
                .replace('\\', "/");
            valid_path(&rel)?;
            found.push(Entry {
                path: rel,
                bytes: meta.len(),
                sha256: sha256(read_locked(&path)?)?,
            });
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

fn revision(entries: &[Entry]) -> Result<String> {
    sha256(serde_json::to_vec(entries)?.as_slice())
}

// Check EOCD before ZipArchive allocates metadata. This schema needs neither
// multi-disk nor ZIP64: every supported archive is below 1 GiB / 4097 files.
fn open_archive(path: &Path) -> Result<(ZipArchive<File>, String)> {
    let mut file = read_locked(path)?;
    let size = file.metadata()?.len();
    ensure!(
        (22..=MAX_ARCHIVE).contains(&size),
        "Save ZIP is empty, truncated or exceeds the archive limit"
    );
    file.seek(SeekFrom::End(-(size.min(65557) as i64)))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    let eocd = (0..=tail.len() - 22)
        .rev()
        .find(|&i| {
            tail[i..i + 4] == *b"PK\x05\x06"
                && i + 22 + u16::from_le_bytes([tail[i + 20], tail[i + 21]]) as usize == tail.len()
        })
        .context("ZIP end record is missing or truncated")?;
    let word = |at| u16::from_le_bytes([tail[eocd + at], tail[eocd + at + 1]]);
    ensure!(
        word(4) == 0
            && word(6) == 0
            && word(8) == word(10)
            && usize::from(word(10)) <= MAX_FILES + 1,
        "Unsupported multi-disk, ZIP64 or excessive ZIP entries"
    );
    file.seek(SeekFrom::Start(0))?;
    let digest = sha256(&mut file)?;
    file.seek(SeekFrom::Start(0))?;
    let mut zip = ZipArchive::new(file).context("Reading ZIP directory")?;
    ensure!(zip.len() <= MAX_FILES + 1, "Too many ZIP entries");
    let mut names = HashSet::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let entry = zip
            .by_index(i)
            .context("Encrypted/corrupted ZIP entries are unsupported")?;
        let name = std::str::from_utf8(entry.name_raw()).context("ZIP paths must be UTF-8")?;
        valid_path(name.trim_end_matches('/'))?;
        ensure!(entry.enclosed_name().is_some(), "Unsafe ZIP member path");
        ensure!(
            entry
                .unix_mode()
                .is_none_or(|mode| matches!(mode & 0o170000, 0 | 0o100000 | 0o040000)),
            "ZIP links and special files are unsupported"
        );
        ensure!(!entry.encrypted(), "Encrypted ZIPs are unsupported");
        ensure!(
            names.insert(name.trim_end_matches('/').to_ascii_lowercase()),
            "Duplicate or case-conflicting ZIP paths"
        );
        if entry.is_dir() {
            ensure!(entry.size() == 0, "ZIP directory contains data");
            continue;
        }
        ensure!(
            entry.size() <= MAX_FILE
                && (entry.size() <= (1 << 20)
                    || entry.size() / entry.compressed_size().max(1) <= 200),
            "Unsafe expanded size/compression ratio"
        );
        total = total
            .checked_add(entry.size())
            .context("ZIP size overflow")?;
        ensure!(
            total <= MAX_TOTAL + MAX_MANIFEST,
            "ZIP expanded size exceeds 513 MiB"
        );
    }
    Ok((zip, digest))
}

fn manifest(zip: &mut ZipArchive<File>, title: &str) -> Result<Manifest> {
    let mut file = zip.by_name(MANIFEST).context(
        "No supported manifest; legacy ZIPs require an explicit mapping and cannot be imported",
    )?;
    ensure!(file.size() <= MAX_MANIFEST, "Manifest exceeds 1 MiB");
    let mut json = Vec::new();
    file.by_ref()
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut json)?;
    ensure!(
        json.len() as u64 <= MAX_MANIFEST,
        "Expanded manifest too large"
    );
    let manifest: Manifest = serde_json::from_slice(&json).context("Invalid save manifest")?;
    validate_manifest(&manifest, title)?;
    Ok(manifest)
}

fn validate_manifest(manifest: &Manifest, title: &str) -> Result<()> {
    ensure!(
        manifest.format == "ArgenLARP-Save-Backup"
            && manifest.schema_version == 1
            && manifest.integration == "xgamesave-v1",
        "Unsupported archive schema or save integration; only schema 1 is supported"
    );
    ensure!(
        manifest.title_id.eq_ignore_ascii_case(title),
        "This save belongs to a different game/title ID"
    );
    ensure!(
        !manifest.files.is_empty() && manifest.files.len() <= MAX_FILES,
        "Invalid save file count"
    );
    let mut unique = HashSet::new();
    let mut total = 0u64;
    for entry in &manifest.files {
        valid_path(&entry.path)?;
        ensure!(
            unique.insert(entry.path.to_ascii_lowercase()),
            "Conflicting manifest file paths"
        );
        ensure!(
            entry.bytes <= MAX_FILE
                && entry.sha256.len() == 64
                && entry.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid file metadata/checksum"
        );
        total = total
            .checked_add(entry.bytes)
            .context("Manifest size overflow")?;
        ensure!(total <= MAX_TOTAL, "Save archive exceeds 512 MiB");
        // A provider/user, service, container and committed v<N>, with a
        // binary manifest or numbered blob. No cache, arbitrary files or .new.
        let parts: Vec<_> = entry.path.split('/').collect();
        ensure!(
            parts.len() == 5
                && parts[0].len() == 16
                && parts[0].bytes().all(|b| b.is_ascii_hexdigit())
                && !parts[1].contains('.')
                && parts[2].contains('~')
                && parts[3]
                    .strip_prefix('v')
                    .and_then(|n| n.parse::<u64>().ok())
                    .is_some_and(|n| n > 0 && parts[3] == format!("v{n}"))
                && (parts[4] == "manifest"
                    || parts[4]
                        .parse::<usize>()
                        .is_ok_and(|n| parts[4] == n.to_string())),
            "Archive contains data outside the committed XGameSave layout"
        );
        ensure!(
            parts[0] == "0009000000000001",
            "Save profile {} is not the runtime's local user (0009000000000001); an explicit profile conversion is required",
            parts[0]
        );
    }
    Ok(())
}

fn transfer(
    zip: &mut ZipArchive<File>,
    manifest: &Manifest,
    destination: Option<&Path>,
) -> Result<()> {
    transfer_zip(zip, manifest, &format!("{PREFIX}saves/"), destination)
}

fn transfer_zip(
    zip: &mut ZipArchive<File>,
    manifest: &Manifest,
    prefix: &str,
    destination: Option<&Path>,
) -> Result<()> {
    let files = (0..zip.len()).try_fold(0usize, |count, i| -> Result<_> {
        Ok(count + usize::from(!zip.by_index(i)?.is_dir()))
    })?;
    ensure!(
        files == manifest.files.len() + usize::from(prefix == format!("{PREFIX}saves/")),
        "ZIP contains missing or unlisted files"
    );
    for expected in &manifest.files {
        let mut input = zip
            .by_name(&format!("{prefix}{}", expected.path))
            .context("Manifest member is missing")?;
        ensure!(
            input.size() == expected.bytes,
            "ZIP and manifest file sizes disagree"
        );
        transfer_member(&mut input, expected, destination)?;
    }
    Ok(())
}

fn transfer_member(
    input: &mut impl Read,
    expected: &Entry,
    destination: Option<&Path>,
) -> Result<()> {
    let mut output = if let Some(root) = destination {
        let path = root.join(&expected.path);
        fs::create_dir_all(path.parent().context("Save member has no parent")?)?;
        no_links(&path)?;
        Some(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .with_context(|| format!("Creating staged save {}", path.display()))?,
        )
    } else {
        None
    };
    let mut hash = Sha256::new();
    let mut count = 0u64;
    let mut bytes = [0u8; 65536];
    loop {
        let n = input.read(&mut bytes)?; // reads to EOF, including ZIP CRC validation
        if n == 0 {
            break;
        }
        count += n as u64;
        ensure!(
            count <= expected.bytes,
            "Actual expanded data exceeds declared size"
        );
        hash.update(&bytes[..n]);
        if let Some(output) = &mut output {
            output.write_all(&bytes[..n])?;
        }
    }
    ensure!(
        count == expected.bytes
            && format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&expected.sha256),
        "Save size/SHA-256 verification failed: {}",
        expected.path
    );
    if let Some(output) = output {
        output.sync_all()?;
    }
    Ok(())
}

enum Content {
    Zip(ZipArchive<File>, String),
    Folder(PathBuf),
}

struct Source {
    content: Content,
    manifest: Manifest,
    digest: String,
    format: &'static str,
}

impl Source {
    fn open(target: &Target, path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute(),
            "Choose an absolute save ZIP or folder path"
        );
        no_links(path)?;
        let (content, manifest, digest, format) = if path.is_dir() {
            let candidates = [
                path.join(&target.title_id).join("saves"),
                path.join("saves"),
            ];
            let roots: Vec<_> = candidates.into_iter().filter(|p| p.is_dir()).collect();
            ensure!(
                roots.len() <= 1,
                "Ambiguous save folder; select its saves directory"
            );
            let root = roots.into_iter().next().unwrap_or_else(|| path.to_owned());
            if root.file_name().is_some_and(|n| n == "saves") {
                if let Some(title) = root
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|n| n.to_str())
                {
                    if title.len() == 8 && title.bytes().all(|b| b.is_ascii_hexdigit()) {
                        ensure!(
                            title.eq_ignore_ascii_case(&target.title_id),
                            "This save folder belongs to a different game/title ID"
                        );
                    }
                }
            }
            let files = walk(&root).context("Reading source save folder")?;
            let digest = revision(&files)?;
            (
                Content::Folder(root),
                native_manifest(&target.title_id, files),
                digest,
                "XGameSave folder",
            )
        } else {
            let (mut zip, digest) = open_archive(path).context("Opening save ZIP")?;
            if zip.index_for_name(MANIFEST).is_some() {
                let manifest = manifest(&mut zip, &target.title_id)?;
                (
                    Content::Zip(zip, format!("{PREFIX}saves/")),
                    manifest,
                    digest,
                    "ArgenLARP backup ZIP",
                )
            } else {
                let mut files = Vec::new();
                let mut selected_prefix = None;
                for i in 0..zip.len() {
                    let mut entry = zip.by_index(i)?;
                    if entry.is_dir() {
                        continue;
                    }
                    let name = entry.name().to_owned();
                    let parts: Vec<_> = name.split('/').collect();
                    let prefix = match parts.len() {
                        5 => String::new(),
                        6 if parts[0] == "saves" => "saves/".into(),
                        7 if parts[1] == "saves" => {
                            ensure!(
                                parts[0].eq_ignore_ascii_case(&target.title_id),
                                "This save ZIP belongs to a different game/title ID"
                            );
                            format!("{}/saves/", parts[0])
                        }
                        _ => bail!(
                            "Unsupported save ZIP. Select an ArgenLARP backup or a committed XGameSave tree (profile/service/container/vN/files). Raw game saves and other archive formats require conversion."
                        ),
                    };
                    ensure!(
                        selected_prefix.as_ref().is_none_or(|p| p == &prefix),
                        "Mixed save ZIP roots are unsupported"
                    );
                    selected_prefix = Some(prefix.clone());
                    files.push(Entry {
                        path: name[prefix.len()..].into(),
                        bytes: entry.size(),
                        sha256: sha256(&mut entry)?,
                    });
                }
                (
                    Content::Zip(zip, selected_prefix.unwrap_or_default()),
                    native_manifest(&target.title_id, sorted(files)),
                    digest,
                    "XGameSave ZIP",
                )
            }
        };
        // A source inside the live tree would be moved by the replacement.
        let live = target.parent.canonicalize()?.join("saves");
        let source_path = match &content {
            Content::Folder(root) => root,
            _ => path,
        }
        .canonicalize()?;
        let lower = |p: &Path| p.to_string_lossy().to_lowercase();
        let source_cmp = PathBuf::from(lower(&source_path));
        let live_cmp = PathBuf::from(lower(&live));
        ensure!(
            !source_cmp.starts_with(&live_cmp)
                && !(matches!(content, Content::Folder(_)) && live_cmp.starts_with(&source_cmp)),
            "Choose a source outside the destination saves; the original import source must remain untouched"
        );
        validate_manifest(&manifest, &target.title_id)?;
        let mut source = Self {
            content,
            manifest,
            digest,
            format,
        };
        source.transfer(None)?;
        validate_container_manifests(&source.manifest.files.clone(), |name| {
            source.read_manifest(name)
        })?;
        Ok(source)
    }

    fn transfer(&mut self, destination: Option<&Path>) -> Result<()> {
        match &mut self.content {
            Content::Zip(zip, prefix) => transfer_zip(zip, &self.manifest, prefix, destination),
            Content::Folder(root) => {
                for expected in &self.manifest.files {
                    transfer_member(
                        &mut read_locked(&root.join(&expected.path))?,
                        expected,
                        destination,
                    )?;
                }
                ensure!(
                    walk(root)? == self.manifest.files,
                    "Source saves changed while reading; import cancelled"
                );
                Ok(())
            }
        }
    }

    fn read_manifest(&mut self, name: &str) -> Result<Vec<u8>> {
        let mut input: Box<dyn Read + '_> = match &mut self.content {
            Content::Zip(zip, prefix) => Box::new(zip.by_name(&format!("{prefix}{name}"))?),
            Content::Folder(root) => Box::new(read_locked(&root.join(name))?),
        };
        let mut bytes = Vec::new();
        input
            .by_ref()
            .take(MAX_MANIFEST + 1)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX_MANIFEST,
            "Container manifest exceeds 1 MiB"
        );
        Ok(bytes)
    }
}

fn native_manifest(title: &str, files: Vec<Entry>) -> Manifest {
    Manifest {
        format: "ArgenLARP-Save-Backup".into(),
        schema_version: 1,
        integration: "xgamesave-v1".into(),
        runtime_version: env!("CARGO_PKG_VERSION").into(),
        title_id: title.into(),
        exported_at: history::now(),
        files,
    }
}

fn preview_at(target: &Target, archive: &Path) -> Result<Preview> {
    ensure!(
        !target.parent.join(JOURNAL).exists(),
        "An interrupted import needs recovery before proceeding"
    );
    let source = Source::open(target, archive)?;
    let existing = walk(&target.saves())?;
    let mut preview = Preview {
        supported: false,
        reason: None,
        title_id: target.title_id.clone(),
        destination: target.saves(),
        archive_sha256: source.digest,
        target_revision: revision(&existing)?,
        existing_files: existing.len(),
        files: Vec::new(),
        bytes: 0,
        profiles: Vec::new(),
        source_format: source.format.into(),
    };
    let manifest = source.manifest;
    preview.profiles = manifest
        .files
        .iter()
        .map(|e| e.path.split('/').take(3).collect::<Vec<_>>().join("/"))
        .collect();
    preview.profiles.sort();
    preview.profiles.dedup();
    preview.bytes = manifest.files.iter().map(|e| e.bytes).sum();
    preview.files = manifest.files;
    preview.supported = true;
    Ok(preview)
}

pub fn preview(config: &Config, path: &Path) -> Result<Preview> {
    let target = Target::from_config(config)?;
    let _lock = target.lock()?;
    preview_at(&target, path)
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Journal {
    id: String,
    had_original: bool,
}

fn recover_at(target: &Target) -> Result<()> {
    let path = target.parent.join(JOURNAL);
    if !path.exists() {
        return Ok(());
    }
    ensure!(
        fs::metadata(&path)?.len() <= 16384,
        "Invalid recovery journal size"
    );
    let journal: Journal = serde_json::from_reader(read_locked(&path)?)?;
    ensure!(
        !journal.id.is_empty()
            && journal.id.len() <= 80
            && journal.id.bytes().all(|b| b.is_ascii_digit() || b == b'-'),
        "Invalid recovery identifier"
    );
    let backup = target.parent.join(BACKUPS).join(&journal.id);
    no_links(&backup)?;
    no_links(&target.saves())?;
    let original = backup.join("original");
    if original.exists() || !journal.had_original {
        if target.saves().exists() {
            ensure!(
                !backup.join("interrupted-new").exists(),
                "Recovery data already exists; inspect the retained backup"
            );
            fs::rename(target.saves(), backup.join("interrupted-new"))?;
        }
        if original.exists() {
            fs::rename(&original, target.saves())?;
        }
    } else {
        ensure!(
            target.saves().is_dir(),
            "Original saves and recovery backup are both missing; journal retained"
        );
    }
    // Retain the journal and all staged content for diagnostics/recovery.
    fs::rename(path, backup.join("recovered.json"))?;
    Ok(())
}

pub fn recover(config: &Config) -> Result<PathBuf> {
    let target = Target::from_config(config)?;
    let _lock = target.lock()?;
    recover_at(&target)?;
    Ok(target.saves())
}

pub fn ensure_recovered(config: &Config) -> Result<()> {
    let target = Target::from_config(config)?;
    let _lock = target.lock()?;
    ensure!(
        !target.parent.join(JOURNAL).exists(),
        "An interrupted save import must be recovered in Save Games before launching"
    );
    Ok(())
}

fn import_at(
    target: &Target,
    path: &Path,
    archive_digest: &str,
    target_revision: &str,
    confirmed: bool,
    checkpoint: impl Fn(&str) -> Result<()>,
) -> Result<Imported> {
    let preview = preview_at(target, path)?;
    ensure!(
        preview.supported,
        "This archive is preview-only and has no supported mapping"
    );
    ensure!(
        preview.archive_sha256 == archive_digest,
        "Archive changed since preview; inspect it again"
    );
    ensure!(
        preview.target_revision == target_revision,
        "Save destination changed since preview; inspect conflicts again"
    );
    ensure!(
        confirmed,
        "Confirm replacing the displayed save destination before importing"
    );
    let id = format!(
        "{}-{}",
        history::now(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    );
    let backup = target.parent.join(BACKUPS).join(&id);
    no_links(&backup)?;
    fs::create_dir_all(&backup)?;
    let staged = backup.join("staged");
    fs::create_dir(&staged)?;
    let mut source = Source::open(target, path)?;
    ensure!(
        source.digest == archive_digest,
        "Archive changed before extraction"
    );
    source.transfer(Some(&staged))?;
    let manifest = source.manifest;
    validate_containers(&staged, &manifest.files)?;
    ensure!(
        walk(&staged)? == sorted(manifest.files.clone()),
        "Staged save tree differs from manifest"
    );
    checkpoint("after-staging")?;
    let live = target.saves();
    no_links(&live)?;
    ensure!(
        revision(&walk(&live)?)? == target_revision,
        "Live saves changed during staging; original preserved"
    );
    let journal = Journal {
        id,
        had_original: live.exists(),
    };
    settings::atomic_write(
        &target.parent.join(JOURNAL),
        &serde_json::to_vec_pretty(&journal)?,
    )?;
    let commit = (|| {
        if journal.had_original {
            fs::rename(&live, backup.join("original"))
                .context("Save files are locked; original saves were preserved")?;
            ensure!(
                revision(&walk(&backup.join("original"))?)? == target_revision,
                "Original save changed at commit"
            );
        }
        checkpoint("after-backup")?;
        fs::rename(&staged, &live)?;
        checkpoint("after-install")?;
        ensure!(
            walk(&live)? == sorted(manifest.files.clone()),
            "Final save verification failed"
        );
        fs::rename(target.parent.join(JOURNAL), backup.join("completed.json"))?;
        Ok(())
    })();
    if let Err(error) = commit {
        if let Err(rollback) = recover_at(target) {
            bail!(
                "Import failed: {error:#}. Recovery needs attention: {rollback:#}. Original/staged data retained in {}",
                backup.display()
            );
        }
        bail!(
            "Import failed and previous saves were restored: {error:#}. Recovery data: {}",
            backup.display()
        );
    }
    Ok(Imported {
        destination: live,
        backup,
        files: manifest.files.len(),
    })
}

pub fn import(
    config: &Config,
    path: &Path,
    archive_digest: &str,
    revision: &str,
    confirmed: bool,
) -> Result<Imported> {
    let target = Target::from_config(config)?;
    let _lock = target.lock()?;
    import_at(&target, path, archive_digest, revision, confirmed, |_| {
        Ok(())
    })
    .with_context(|| format!("Importing {} into {}. Check access permissions and close applications locking these files", path.display(), target.saves().display()))
}

fn sorted(mut files: Vec<Entry>) -> Vec<Entry> {
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

// Validate the runtime's length-prefixed binary container manifest, and require
// exactly the numbered blobs it names. Importing a valid ZIP must not install
// a structurally broken save that XGameSave would later prune.
fn validate_containers(root: &Path, entries: &[Entry]) -> Result<()> {
    validate_container_manifests(entries, |name| {
        let path = root.join(name);
        ensure!(
            fs::metadata(&path)?.len() <= MAX_MANIFEST,
            "Container manifest exceeds 1 MiB"
        );
        Ok(fs::read(path)?)
    })
}

fn validate_container_manifests(
    entries: &[Entry],
    mut read: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<()> {
    let mut containers: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    for entry in entries {
        let (dir, file) = entry
            .path
            .rsplit_once('/')
            .context("Missing container path")?;
        containers
            .entry(dir.into())
            .or_default()
            .insert(file.into());
    }
    for (dir, files) in containers {
        ensure!(
            files.contains("manifest"),
            "Save container has no committed manifest"
        );
        let data = read(&format!("{dir}/manifest"))?;
        let mut at = 0usize;
        let mut strings = Vec::new();
        while at < data.len() {
            ensure!(at + 4 <= data.len(), "Truncated container manifest");
            let len = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
            at += 4;
            ensure!(
                len <= 65536 && len <= data.len() - at && strings.len() <= MAX_FILES + 2,
                "Invalid container manifest length"
            );
            strings.push(std::str::from_utf8(&data[at..at + len])?.to_owned());
            at += len;
        }
        ensure!(
            strings.len() >= 2,
            "Container manifest has no name/display name"
        );
        let hash = strings[0].bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        let mut readable: String = strings[0]
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect();
        readable.truncate(100);
        let actual = dir.split('/').nth(2).context("Missing container folder")?;
        ensure!(
            actual.eq_ignore_ascii_case(&format!("{readable}~{hash:016x}")),
            "Container folder does not match its manifest name; the game would ignore this save: {dir}"
        );
        let blobs = strings.len() - 2;
        ensure!(
            files.len() == blobs + 1 && (0..blobs).all(|i| files.contains(&i.to_string())),
            "Missing or unlisted save blob"
        );
        let mut names = HashSet::new();
        ensure!(
            strings[2..].iter().all(|s| names.insert(s)),
            "Duplicate blob names in container manifest"
        );
    }
    Ok(())
}

fn export_at(target: &Target, output: &Path) -> Result<PathBuf> {
    ensure!(
        !target.parent.join(JOURNAL).exists(),
        "Recover the interrupted save import before exporting"
    );
    let files = walk(&target.saves())?;
    ensure!(!files.is_empty(), "No committed saves found for this title");
    let manifest = Manifest {
        format: "ArgenLARP-Save-Backup".into(),
        schema_version: 1,
        integration: "xgamesave-v1".into(),
        runtime_version: env!("CARGO_PKG_VERSION").into(),
        title_id: target.title_id.clone(),
        exported_at: history::now(),
        files,
    };
    validate_containers(&target.saves(), &manifest.files)?;
    no_links(output)?;
    let parent = output.parent().context("Export path has no directory")?;
    ensure!(
        output.is_absolute() && !output.starts_with(target.saves()),
        "Choose an absolute ZIP destination outside live saves"
    );
    fs::create_dir_all(parent)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut zip = ZipWriter::new(staged.as_file_mut());
        // Stored is intentional: archives remain bounded and our own exports
        // cannot exceed the importer's decompression-ratio limit on zero blobs.
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .unix_permissions(0o600);
        zip.start_file(MANIFEST, options)?;
        zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        for entry in &manifest.files {
            zip.start_file(format!("{PREFIX}saves/{}", entry.path), options)?;
            let mut input = read_locked(&target.saves().join(&entry.path))?;
            ensure!(
                std::io::copy(
                    &mut Read::by_ref(&mut input).take(entry.bytes + 1),
                    &mut zip
                )? == entry.bytes,
                "Save changed during export"
            );
        }
        zip.finish()?;
    }
    staged.as_file().sync_all()?;
    // Close our writer before reopening with FILE_SHARE_READ. Windows denies
    // that restricted read while even our own write handle remains open.
    let staged = staged.into_temp_path();
    let (mut archive, _) = open_archive(&staged)?;
    let checked = manifest_from_export(&mut archive, &target.title_id)?;
    transfer(&mut archive, &checked, None)?;
    ensure!(
        walk(&target.saves())? == manifest.files,
        "Saves changed during export; no archive was published"
    );
    drop(archive);
    staged.persist_noclobber(output).map_err(|e| {
        anyhow::anyhow!("Export destination already exists or cannot be written: {e}")
    })?;
    Ok(output.to_owned())
}

fn manifest_from_export(zip: &mut ZipArchive<File>, title: &str) -> Result<Manifest> {
    manifest(zip, title)
}

pub fn export(config: &Config, output: &Path) -> Result<PathBuf> {
    let target = Target::from_config(config)?;
    let _lock = target.lock()?;
    export_at(&target, output)
}

#[cfg(test)]
#[path = "saves/tests.rs"]
mod tests;
