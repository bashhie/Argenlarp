//! INI persistence adapted from VODKA, GPL-3.0-or-later. Argenlarp 2026-12-09.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::Path,
};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};

#[allow(dead_code, unused_imports)]
#[rustfmt::skip]
#[path = "../../../argenlarp-integration/runtime-extreme/settings.rs"]
pub(crate) mod title;
pub use title::{Page, SETTINGS};

pub type Values = BTreeMap<String, String>;
pub const DEFAULT: &str = "default";

// Include the original advanced option set. Its runtime schema explicitly marks
// host effects as untested; the desktop must not hide or claim to verify them.
fn supported(def: &&title::Setting) -> bool {
    !def.ini_only() && !UNAVAILABLE_SETTINGS.contains(&def.key)
}
const UNAVAILABLE_SETTINGS: &[&str] = &[
    "desired_fps",
    "graphics_quality_preset",
    "texture_quality",
    "sharpen_intensity",
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    key: &'static str,
    label: &'static str,
    description: &'static str,
    choices: Vec<&'static str>,
    default_detail: Option<&'static str>,
    advanced: bool,
    launch_only: bool,
    runtime_effect: &'static str,
    restart_reason: Option<&'static str>,
}

pub fn definitions() -> Vec<Definition> {
    SETTINGS
        .iter()
        .filter(supported)
        .map(|def| Definition {
            key: def.key,
            label: def.label,
            description: def.about,
            choices: def.choices.iter().map(|choice| choice.text).collect(),
            default_detail: def.target.layer_default(),
            advanced: def.page == Page::Untested
                || matches!(def.key, "hud_placement" | "hud_scale" | "first_person"),
            launch_only: matches!(def.when, title::When::Start(_)),
            runtime_effect: match def.when {
                title::When::Now => "immediate",
                title::When::Reset => "frameReset",
                title::When::Start(_) => "restart",
            },
            restart_reason: match def.when {
                title::When::Start(why) => Some(why),
                _ => None,
            },
        })
        .collect()
}

fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    Some((key, value.split([';', '#']).next()?.trim()))
}

fn legacy_locale(value: &str) -> Option<&'static str> {
    let lower = value.to_ascii_lowercase();
    let alias = match lower.as_str() {
        "default" | "auto" => "auto", "en" => "en-US", "es" => "es-ES", "fr" => "fr-FR",
        "de" => "de-DE", "it" => "it-IT", "pt" => "pt-BR", "ru" => "ru-RU", "pl" => "pl-PL",
        "ko" => "ko-KR", "zh" => "zh-CN", _ => value,
    };
    crate::config::GAME_LANGUAGES.iter().copied().find(|locale| locale.eq_ignore_ascii_case(alias))
}

/// Preserve old INI bytes while adapting its final language entry to the native
/// locale service. Explicit launcher selections remain authoritative.
pub fn legacy_game_language(text: &str) -> Option<&'static str> {
    text.trim_start_matches('\u{feff}').lines().filter_map(entry)
        .rfind(|(key, _)| *key == "language")
        .and_then(|(_, value)| legacy_locale(value))
}

fn parse_value(def: &title::Setting, value: &str) -> Option<&'static str> {
    if value.eq_ignore_ascii_case(DEFAULT) {
        return Some(DEFAULT);
    }
    let value = if def.key == "resolution" {
        match value.to_ascii_lowercase().as_str() {
            "4k" | "2160p" => "3840x2160",
            "1440p" => "2560x1440",
            "1080p" => "1920x1080",
            "936p" => "1664x936",
            "720p" => "1280x720",
            _ => value,
        }
    } else {
        value
    };
    def.choices
        .iter()
        .find(|choice| choice.text.eq_ignore_ascii_case(value))
        .or_else(|| {
            let number = value.parse::<f64>().ok()?;
            def.choices
                .iter()
                .find(|choice| (choice.value - number).abs() < 1e-4)
        })
        .map(|choice| choice.text)
}

fn parse(text: &str) -> Values {
    let mut values = Values::new();
    for (key, value) in text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(entry)
    {
        if let Some(def) = SETTINGS.iter().find(|def| supported(def) && def.key == key)
            && let Some(value) = parse_value(def, value)
        {
            if value == DEFAULT {
                values.remove(key);
            } else {
                values.insert(key.into(), value.into());
            }
        }
    }
    values
}

pub fn read_optional(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error).with_context(|| format!("Reading {}", path.display())),
    }
}

/// Same last-entry, comment and default rules as the runtime's layer_value.
/// This only reads a path override; it never adds it to graphics profiles.
pub fn pipeline_cache_override(text: &str) -> Option<&str> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(entry)
        .filter(|(key, _)| *key == "pipeline_cache_dir")
        .map(|(_, value)| value.trim_matches('"').trim())
        .next_back()
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case(DEFAULT))
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path
        .parent()
        .context("Destination has no parent directory")?;
    fs::create_dir_all(parent).with_context(|| format!("Creating {}", parent.display()))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(data)?;
    file.as_file().sync_all()?;
    file.persist(path)
        .with_context(|| format!("Replacing {}", path.display()))?;
    Ok(())
}

/// Cooperating desktop instances must check the revision under the same OS
/// lock. Keep the small lock file: unlinking it would let another process lock
/// a different inode. The OS releases ownership after a crash.
pub fn write_lock(path: &Path) -> Result<fs::File> {
    let parent = path
        .parent()
        .context("Destination has no parent directory")?;
    fs::create_dir_all(parent)?;
    let lock = path.with_extension("write-lock");
    if let Ok(metadata) = lock.symlink_metadata() {
        ensure!(
            !metadata.file_type().is_symlink(),
            "Configuration lock cannot be a link"
        );
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                metadata.file_attributes() & 0x400 == 0,
                "Configuration lock cannot be a reparse point"
            );
        }
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock)?;
    file.lock().context("Locking configuration for writing")?;
    Ok(file)
}

pub fn load(path: &Path) -> Result<Values> {
    let mut values = parse(&read_optional(path)?);
    let sidecar = path.with_file_name("argenlarp-launch-settings.json");
    match fs::read(&sidecar) {
        Ok(bytes) => {
            let launch: Values = serde_json::from_slice(&bytes)?;
            for (key, value) in launch {
                let def = SETTINGS.iter().find(|s| s.key == key && s.at_launch())
                    .with_context(|| format!("Unknown launcher-side VODKA option: {key}"))?;
                let canonical = parse_value(def, &value)
                    .with_context(|| format!("Invalid launcher-side value for {key}: {value}"))?;
                if canonical == DEFAULT { values.remove(&key); }
                else { values.insert(key, canonical.into()); }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).context("Reading launcher-only settings"),
    }
    Ok(values)
}

pub fn inherited_values(path: &Path) -> Result<Values> {
    let definitions = crate::inherited::definitions();
    let mut values = Values::new();
    let text = read_optional(path)?;
    for (key, value) in text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(entry)
    {
        if SETTINGS.iter().any(|d| d.key == key) {
            continue;
        }
        if let Some(def) = definitions.iter().find(|d| d.key == key) {
            if value.eq_ignore_ascii_case(DEFAULT) {
                values.remove(key);
            } else if def.choices.iter().any(|v| v.eq_ignore_ascii_case(value)) {
                values.insert(key.into(), value.into());
            }
        }
    }
    Ok(values)
}

fn comment_only(line: &str) -> Option<String> {
    let (_, value) = line.split_once('=')?;
    let i = value.find([';', '#'])?;
    let leading = &line[..line.len() - line.trim_start().len()];
    Some(format!("{leading}{}", &value[i..]))
}

fn rewrite(text: &str, changes: &Values) -> Result<String> {
    let defs: HashMap<_, _> = SETTINGS
        .iter()
        .filter(supported)
        .map(|def| (def.key, def))
        .collect();
    for (key, value) in changes {
        let def = defs
            .get(key.as_str())
            .with_context(|| format!("Unknown setting {key}"))?;
        ensure!(
            value == DEFAULT || def.choices.iter().any(|choice| choice.text == value),
            "Invalid value for {}",
            def.label
        );
    }

    let (bom, source) = text
        .strip_prefix('\u{feff}')
        .map_or(("", text), |source| ("\u{feff}", source));
    let newline = if source.contains("\r\n") || source.is_empty() {
        "\r\n"
    } else {
        "\n"
    };
    let lines: Vec<_> = source.lines().collect();
    let last: HashMap<_, _> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| entry(line).map(|(key, _)| (key, i)))
        .collect();
    let mut written = HashSet::new();
    let mut out = Vec::with_capacity(lines.len() + changes.len());
    for (i, line) in lines.into_iter().enumerate() {
        let Some((key, _value)) = entry(line) else {
            out.push(line.to_owned());
            continue;
        };
        let Some(_) = defs.get(key) else {
            out.push(line.to_owned());
            continue;
        };

        if let Some(new) = changes.get(key) {
            if new != DEFAULT && last.get(key) == Some(&i) {
                let (prefix, value) = line.split_once('=').unwrap();
                let after_indent = value.trim_start();
                let whitespace = &value[..value.len() - after_indent.len()];
                let suffix = after_indent.find([';', '#']).map_or("", |pos| {
                    let start = after_indent[..pos].trim_end().len();
                    &after_indent[start..]
                });
                let suffix = if suffix.starts_with([';', '#']) {
                    format!(" {suffix}")
                } else {
                    suffix.to_owned()
                };
                out.push(format!("{prefix}={whitespace}{new}{suffix}"));
                written.insert(key);
            } else if let Some(comment) = comment_only(line) {
                out.push(comment);
            }
        } else {
            // Only requested keys change. F10 edits, explicit defaults and
            // start-only settings remain byte-for-byte when left alone.
            out.push(line.to_owned());
        }
    }

    for (page, section) in [(Page::Picture, "picture"), (Page::Untested, "untested")] {
        let additions: Vec<_> = SETTINGS
            .iter()
            .filter_map(|def| {
                let value = changes.get(def.key)?;
                (def.page == page && value != DEFAULT && !written.contains(def.key))
                    .then(|| format!("{} = {value}", def.key))
            })
            .collect();
        if additions.is_empty() {
            continue;
        }
        let header = format!("[{section}]");
        if let Some(start) = out
            .iter()
            .rposition(|line| line.trim().eq_ignore_ascii_case(&header))
        {
            let end = out[start + 1..]
                .iter()
                .position(|line| line.trim_start().starts_with('['))
                .map_or(out.len(), |next| start + 1 + next);
            let after = (start + 1..end)
                .rev()
                .find(|i| entry(&out[*i]).is_some())
                .unwrap_or(start);
            out.splice(after + 1..after + 1, additions);
        } else {
            if out.last().is_some_and(|line| !line.is_empty()) {
                out.push(String::new());
            }
            out.push(header);
            out.extend(additions);
        }
    }

    if out.is_empty() {
        return Ok(bom.to_owned());
    }
    let rewritten = format!("{bom}{}{newline}", out.join(newline));
    let values = parse(&rewritten);
    crate::vodka::validate_graphics(&values)?;
    Ok(rewritten)
}

pub fn validate_values(values: &Values) -> Result<()> {
    rewrite("", values).map(|_| ())
}

pub fn replacement(values: &Values) -> Values {
    SETTINGS
        .iter()
        .filter(supported)
        .map(|d| {
            (
                d.key.to_owned(),
                values.get(d.key).cloned().unwrap_or_else(|| DEFAULT.into()),
            )
        })
        .collect()
}

pub fn save(path: &Path, changes: &Values) -> Result<Values> {
    if changes.is_empty() {
        return load(path);
    }
    let mut combined = load(path)?;
    for (key, value) in changes {
        combined.insert(key.clone(), value.clone());
    }
    validate_values(&combined)?;
    let launch_keys: HashSet<_> = SETTINGS
        .iter()
        .filter(|s| s.at_launch())
        .map(|s| s.key)
        .collect();
    let sidecar = path.with_file_name("argenlarp-launch-settings.json");
    let launch: Values = combined
        .iter()
        .filter(|(k, v)| launch_keys.contains(k.as_str()) && v.as_str() != DEFAULT)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if changes.keys().any(|key| launch_keys.contains(key.as_str())) {
        atomic_write(&sidecar, &serde_json::to_vec_pretty(&launch)?)?;
    }
    let before = read_optional(path)?;
    let mut native = changes.clone();
    // Resolution belongs to the launcher sidecar and LARP_RESOLUTION only.
    // Remove a legacy INI entry when explicitly changed; preserve other bytes.
    for key in launch_keys {
        if native.contains_key(key) {
            native.insert(key.into(), DEFAULT.into());
        }
    }
    let after = rewrite(&before, &native)?;
    if before != after || !path.exists() {
        atomic_write(path, after.as_bytes())?;
    }
    load(path)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub path: std::path::PathBuf,
    pub values: Values,
    pub revision: String,
    pub warnings: Vec<String>,
}
pub fn snapshot(path: &Path) -> Result<Snapshot> {
    let text = read_optional(path)?;
    let warnings = text.trim_start_matches('\u{feff}').lines().filter_map(entry).filter_map(|(key,value)| {
        if value.eq_ignore_ascii_case(DEFAULT) || key == "pipeline_cache_dir"
            || (key == "language" && legacy_locale(value).is_some())
            || SETTINGS.iter().any(|def| def.key == key && def.ini_only()) { return None; }
        match SETTINGS.iter().find(|d| supported(d) && d.key == key) {
            Some(def) => parse_value(def, value).is_none().then(|| format!("{key}: unsupported stored value '{value}' is preserved and must be reviewed.")),
            None => Some(format!("{key}={value}: unsupported by the selected VODKA settings schema; preserved for recovery.")),
        }
    }).collect();
    let mut warnings: Vec<String> = warnings;
    for (key, value) in inherited_values(path)? {
        warnings.push(format!("{key}={value}: inherited launcher option found in this INI. Review command reports whether Argenlarp can apply it; Settings can override it explicitly."));
    }
    Ok(Snapshot {
        path: path.to_owned(),
        values: load(path)?,
        revision: {
            let mut digest = Sha256::new();
            digest.update(text.as_bytes());
            digest.update(b"\0ARGENLARP_LAUNCH_SETTINGS\0");
            if let Ok(bytes) = fs::read(path.with_file_name("argenlarp-launch-settings.json")) {
                digest.update(bytes);
            }
            format!("{:x}", digest.finalize())
        },
        warnings,
    })
}
pub fn save_checked(path: &Path, changes: &Values, revision: &str) -> Result<Snapshot> {
    let _lease = write_lock(path)?;
    ensure!(
        snapshot(path)?.revision == revision,
        "Settings changed outside the launcher. Reload before saving."
    );
    save(path, changes)?;
    snapshot(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_resolution_sidecar_is_rejected_without_rewriting_it() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.ini");
        let sidecar = p.with_file_name("argenlarp-launch-settings.json");
        let bad = br#"{"resolution":"0x0"}"#;
        fs::write(&sidecar, bad).unwrap();
        assert!(load(&p).is_err());
        assert_eq!(fs::read(&sidecar).unwrap(), bad);
        fs::write(&sidecar, br#"{"resolution":"720p"}"#).unwrap();
        assert_eq!(load(&p).unwrap()["resolution"], "1280x720");
    }
    #[test]
    fn retained_legacy_language_maps_to_native_locale_without_rewriting_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = crate::config::Config::default();
        c.paths.data_dir = dir.path().to_owned();
        let file = crate::compatibility::settings_path(&c).unwrap();
        atomic_write(&file, b"[picture]\nlanguage=es ; retained\nframe_generation=off\n").unwrap();
        assert!(snapshot(&file).unwrap().warnings.is_empty());
        let p = crate::compatibility::plan(&c, dir.path(), crate::process::Kind::Play).unwrap();
        p.ensure_supported().unwrap();
        assert_eq!(p.environment["LARP_GAME_LANGUAGE"], "es-ES");
        c.launch.game_language = "es-MX".into();
        assert_eq!(crate::compatibility::plan(&c, dir.path(), crate::process::Kind::Play).unwrap().environment["LARP_GAME_LANGUAGE"], "es-MX");
        assert!(fs::read_to_string(&file).unwrap().contains("language=es ; retained"));
        assert_eq!(legacy_game_language("language=es\nlanguage=auto\n"), Some("auto"));
        assert_eq!(legacy_game_language("language=es\nlanguage=invalid\n"), None);
    }
    #[test]
    fn manual_warp_settings_survive_graphics_edits_and_do_not_block_launch() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path());
        let manual = "[layer]\nframe_warp = on ; manual opt-in\n[picture]\nframe_rate = 40\n";
        fs::write(&file, manual).unwrap();
        assert!(snapshot(&file).unwrap().warnings.is_empty());
        assert!(definitions().iter().all(|d| !d.key.starts_with("frame_warp")));
        save(&file, &Values::from([("frame_rate".into(), "60".into())])).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains("frame_warp = on ; manual opt-in"));
        assert!(save(&file, &Values::from([("frame_warp".into(), "off".into())])).is_err());
    }
    #[test]
    fn resolution_stays_outside_native_ini_and_stale_sidecar_writes_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path());
        fs::write(&file, "[picture]\nframe_rate = 40\n").unwrap();
        let before = snapshot(&file).unwrap();
        save_checked(
            &file,
            &Values::from([("resolution".into(), "1280x720".into())]),
            &before.revision,
        )
        .unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("resolution"));
        assert_eq!(load(&file).unwrap()["resolution"], "1280x720");
        assert!(
            save_checked(
                &file,
                &Values::from([("resolution".into(), "1920x1080".into())]),
                &before.revision
            )
            .is_err()
        );
    }

    #[test]
    fn consumerless_controls_and_incompatible_generation_never_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = path(dir.path());
        let original = "upscaler=dlss\nframe_generation=2x\ntexture_quality=high\nfuture=keep\n";
        fs::write(&path, original).unwrap();
        for changes in [
            Values::from([("upscaler".into(), "off".into())]),
            Values::from([("texture_quality".into(), "low".into())]),
        ] {
            assert!(save(&path, &changes).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
        assert!(
            definitions()
                .iter()
                .all(|d| !UNAVAILABLE_SETTINGS.contains(&d.key))
        );
        save(
            &path,
            &Values::from([
                ("upscaler".into(), "off".into()),
                ("frame_generation".into(), "off".into()),
            ]),
        )
        .unwrap();
        let after = fs::read_to_string(&path).unwrap();
        assert!(after.contains("texture_quality=high") && after.contains("future=keep"));
    }
    fn path(dir: &Path) -> std::path::PathBuf {
        dir.join("settings.ini")
    }
    #[test]
    fn simultaneous_revisions_allow_only_one_writer_and_unchanged_values_reuse_bytes() {
        let temp = tempfile::tempdir().unwrap();
        let path = path(temp.path());
        fs::write(&path, "[picture]\nframe_rate = 40\nfuture = keep\n").unwrap();
        let revision = snapshot(&path).unwrap().revision;
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        save_checked(
            &path,
            &Values::from([("frame_rate".into(), "40".into())]),
            &revision,
        )
        .unwrap();
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let writes: Vec<_> = ["30", "60"]
            .into_iter()
            .map(|value| {
                let (path, revision, barrier) = (path.clone(), revision.clone(), barrier.clone());
                std::thread::spawn(move || {
                    barrier.wait();
                    save_checked(
                        &path,
                        &Values::from([("frame_rate".into(), value.into())]),
                        &revision,
                    )
                    .is_ok()
                })
            })
            .collect();
        assert_eq!(
            writes
                .into_iter()
                .map(|thread| thread.join().unwrap())
                .filter(|ok| *ok)
                .count(),
            1
        );
        assert!(fs::read_to_string(path).unwrap().contains("future = keep"));
    }
    #[test]
    fn stale_updates_are_rejected_and_reset_preserves_unrelated_data() {
        let dir = tempfile::tempdir().unwrap();
        let original = "; user note\n[picture]\nresolution = 1080p\nframe_rate = 30 ; cap\nfuture = yes\n[layer]\npipeline_cache_dir = elsewhere\n";
        atomic_write(&path(dir.path()), original.as_bytes()).unwrap();
        let before = snapshot(&path(dir.path())).unwrap();
        assert_eq!(before.values["resolution"], "1920x1080");
        let changed = original.replace("frame_rate = 30", "frame_rate = 60");
        atomic_write(&path(dir.path()), changed.as_bytes()).unwrap();
        assert!(
            save_checked(
                &path(dir.path()),
                &Values::from([("frame_rate".into(), "40".into())]),
                &before.revision
            )
            .is_err()
        );
        assert_eq!(read_optional(&path(dir.path())).unwrap(), changed);
        let current = snapshot(&path(dir.path())).unwrap();
        let reset = definitions()
            .iter()
            .map(|d| (d.key.into(), DEFAULT.into()))
            .collect();
        save_checked(&path(dir.path()), &reset, &current.revision).unwrap();
        let result = read_optional(&path(dir.path())).unwrap();
        assert!(result.contains("; user note"));
        assert!(result.contains("future = yes"));
        assert!(result.contains("pipeline_cache_dir = elsewhere"));
        assert!(result.contains("; cap"));
        assert!(load(&path(dir.path())).unwrap().is_empty());
    }
    #[test]
    fn invalid_changes_never_replace_existing_settings() {
        let dir = tempfile::tempdir().unwrap();
        let original = "[picture]\nframe_rate=60\n";
        atomic_write(&path(dir.path()), original.as_bytes()).unwrap();
        assert!(
            save(
                &path(dir.path()),
                &Values::from([("frame_rate".into(), "9000".into())])
            )
            .is_err()
        );
        assert_eq!(read_optional(&path(dir.path())).unwrap(), original);
        for d in definitions() {
            assert!(
                d.choices
                    .iter()
                    .all(|v| rewrite("", &Values::from([(d.key.into(), (*v).into())])).is_ok())
            );
        }
    }

    #[test]
    fn round_trip_preserves_comments_sections_and_f10_edits() {
        let temp = tempfile::tempdir().unwrap();
        let original = concat!(
            "\u{feff}; header\r\n[picture]\r\n",
            "frame_rate = 40 ; cap\r\n",
            "frame_rate = 60 # active\r\n",
            "resolution = 1280x720 ; launch only\r\n",
            "taa = default ; existing note\r\n",
            "upscaler_mode = 0.5\r\n",
            "newer_key = setting\r\n",
            "[untested]\r\n",
            "water_quality = high\r\n",
        );
        atomic_write(&path(temp.path()), original.as_bytes()).unwrap();
        assert_eq!(
            load(&path(temp.path())).unwrap()["upscaler_mode"],
            "performance"
        );
        let edits = Values::from([
            ("frame_rate".into(), "30".into()),
            ("motion_blur".into(), "off".into()),
            ("texture_detail".into(), "full".into()),
        ]);
        let loaded = save(&path(temp.path()), &edits).unwrap();
        let updated = fs::read_to_string(path(temp.path())).unwrap();
        assert!(updated.starts_with("\u{feff}; header\r\n[picture]"));
        for comment in ["; cap", "# active", "; launch only", "; existing note"] {
            assert!(updated.contains(comment));
        }
        assert!(updated.contains("newer_key = setting"));
        assert!(updated.contains("water_quality = high"));
        assert_eq!(loaded["frame_rate"], "30");
        assert_eq!(loaded, load(&path(temp.path())).unwrap());
        assert!(updated.contains("resolution = 1280x720"));
        assert!(updated.contains("taa = default"));
        assert_eq!(rewrite(&updated, &edits).unwrap(), updated);
    }

    #[test]
    fn removing_a_default_override_does_not_reactivate_a_duplicate() {
        let text = "taa = 1\ntaa = default\n";
        let cleaned = rewrite(text, &Values::new()).unwrap();
        assert!(parse(&cleaned).is_empty());
    }

    #[test]
    fn supported_graphics_round_trip_and_unknown_fields_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        let edits = Values::from([
            ("motion_blur".into(), "off".into()),
            ("upscaler".into(), "dlss".into()),
            ("texture_detail".into(), "full".into()),
        ]);
        let loaded = save(&path(temp.path()), &edits).unwrap();
        assert_eq!(loaded["motion_blur"], "off");
        assert_eq!(loaded["upscaler"], "dlss");
        assert!(
            rewrite(
                "",
                &Values::from([("unknown_quality".into(), "high".into())])
            )
            .is_err()
        );
        assert!(
            rewrite(
                "",
                &Values::from([("resolution".into(), "1920x1080".into())])
            )
            .is_ok()
        );
    }
    #[test]
    fn vodka_native_lod_key_is_preserved_and_argenlarp_alias_is_refused() {
        let source = "[untested]\nlod_scale = 2 ; old note\nobject_detail_distance = 1\n";
        let edited = rewrite(source, &Values::from([("lod_scale".into(), "0.5".into())])).unwrap();
        assert!(edited.contains("lod_scale = 0.5"));
        assert!(edited.contains("; old note"));
        assert_eq!(parse(&edited)["lod_scale"], "0.5");
        assert!(
            rewrite(
                source,
                &Values::from([("object_detail_distance".into(), "0.5".into())])
            )
            .is_err()
        );
    }

    #[cfg(windows)]
    #[test]
    fn failed_replacement_keeps_original_bytes_and_removes_temporary_files() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = tempfile::tempdir().unwrap();
        let destination = path(t.path());
        fs::write(&destination, "frame_rate=40\n").unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&destination)
            .unwrap();
        let before = snapshot(&destination).unwrap();
        assert!(
            save_checked(
                &destination,
                &Values::from([("frame_rate".into(), "60".into())]),
                &before.revision
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(&destination).unwrap(), "frame_rate=40\n");
        let remaining: HashSet<_> = fs::read_dir(t.path())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name())
            .collect();
        assert_eq!(
            remaining,
            HashSet::from([
                std::ffi::OsString::from("settings.ini"),
                std::ffi::OsString::from("settings.write-lock")
            ])
        );
        drop(held);
    }
}
