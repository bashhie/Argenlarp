//! Adapted from skuza-oss/vodka launcher/config.rs, GPL-3.0-or-later.
//! Argenlarp 2026-12-09: own identity, runtime paths, validation and preferences.
use crate::settings;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Component, Path, PathBuf},
};

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const CONFIG_FILE: &str = "launcher-config.json";
pub const GAME_LANGUAGES: &[&str] = &["auto", "en-US", "fr-FR", "de-DE", "it-IT", "es-ES", "es-MX",
    "pt-BR", "pt-PT", "ru-RU", "pl-PL", "ko-KR", "zh-CN", "zh-TW"];
pub const LAUNCHER_LANGUAGES: &[&str] = &["en", "zh-CN", "zh-TW", "es", "pt-BR", "fr", "de", "ru", "it", "pl", "tr", "ko"];

/// Read only: discovery never adopts or rewrites another launcher's settings.
pub fn legacy_candidates() -> Vec<PathBuf> {
    [env::var_os("APPDATA"), env::var_os("LOCALAPPDATA")]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .map(|base| base.join("app.skuza.vodka").join(CONFIG_FILE))
        .filter(|file| file.is_file())
        .collect()
}

pub fn import_legacy(path: &Path) -> Result<Config> {
    ensure!(
        path.is_absolute() && path.is_file(),
        "Choose an existing launcher configuration JSON"
    );
    ensure!(
        fs::metadata(path)?.len() <= 1024 * 1024,
        "Launcher configuration exceeds 1 MiB"
    );
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
    ensure!(
        value.is_object() && value.get("paths").is_some() && value.get("launch").is_some(),
        "Not a launcher configuration"
    );
    migrate_legacy(&mut value);
    let config: Config = serde_json::from_value(value)?;
    config.validate()?;
    Ok(config)
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Paths {
    pub game_dir: PathBuf,
    pub game_exe: PathBuf,
    pub larp_exe: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub controls: PathBuf,
    pub shader_replace: PathBuf,
    pub pipeline_cache: PathBuf,
    pub dlss_dir: PathBuf,
    pub fsr_dir: PathBuf,
    pub streamline_dir: PathBuf,
    pub sdl_dir: PathBuf,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchOptions {
    pub profile: String,
    pub console: String,
    pub skip_intro: bool,
    pub auto_minimize: bool,
    pub hide_pipeline_banner: bool,
    pub game_language: String,
    pub kept_mips_mb: Option<u64>,
    pub stream_budget: Option<u64>,
    pub card_budget: Option<u64>,
    pub perf_overlay: String,
    pub dred: bool,
    pub no_mods: bool,
    pub display_mode: String,
    pub fg_backend: String,
    pub dlss_preset: String,
    pub log_level: String,
    pub recording_mode: String,
    pub preparation_mode: String,
    pub collect_telemetry: bool,
    pub title_args: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            profile: "default".into(),
            console: "default".into(),
            skip_intro: false,
            auto_minimize: true,
            hide_pipeline_banner: false,
            game_language: "auto".into(),
            kept_mips_mb: None,
            stream_budget: None,
            card_budget: None,
            perf_overlay: "default".into(),
            dred: false,
            no_mods: false,
            display_mode: "default".into(),
            fg_backend: "default".into(),
            dlss_preset: "default".into(),
            log_level: "info".into(),
            recording_mode: "default".into(),
            preparation_mode: "balanced".into(),
            collect_telemetry: false,
            title_args: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub language: String,
    pub theme: String,
    pub scale: u16,
    pub close_behavior: String,
    pub disk_logging: bool,
    pub accent: String,
    pub motion: String,
    pub background: String,
    pub panel_opacity: u16,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: "en".into(),
            theme: "celeste".into(),
            scale: 100,
            close_behavior: "ask".into(),
            disk_logging: true,
            accent: String::new(),
            motion: "system".into(),
            background: "ambient".into(),
            panel_opacity: 100,
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicsProfile {
    pub id: String,
    pub name: String,
    pub values: settings::Values,
}

pub fn default_shortcuts() -> BTreeMap<String, String> {
    [
        ("launch", "Ctrl+Enter"),
        ("Dashboard", "Alt+1"),
        ("Play", "Alt+2"),
        ("Graphics", "Alt+3"),
        ("PC Setup", "Alt+4"),
        ("Runtimes", "Alt+5"),
        ("Diagnostics", "Alt+6"),
        ("Profiles", "Alt+7"),
        ("Updates", "Alt+8"),
        ("Keybinds", "Ctrl+K"),
        ("Settings", "Ctrl+Comma"),
        ("refresh-diagnostics", "Ctrl+R"),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v.into()))
    .collect()
}

pub fn validate_shortcuts(shortcuts: &BTreeMap<String, String>) -> Result<()> {
    let defaults = default_shortcuts();
    let mut used = std::collections::HashSet::new();
    for (action, chord) in shortcuts {
        ensure!(
            defaults.contains_key(action),
            "Unknown launcher shortcut action"
        );
        if chord.is_empty() {
            continue;
        }
        let parts: Vec<_> = chord.split('+').collect();
        ensure!(
            parts.len() >= 2 && parts.len() <= 4,
            "Shortcuts need Ctrl or Alt plus a key"
        );
        let (key, modifiers) = parts.split_last().unwrap();
        ensure!(
            modifiers
                .iter()
                .all(|p| ["Ctrl", "Alt", "Shift"].contains(p))
                && (modifiers.contains(&"Ctrl") || modifiers.contains(&"Alt")),
            "Invalid shortcut modifiers"
        );
        ensure!(
            modifiers
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>()
                .len()
                == modifiers.len(),
            "Repeated shortcut modifier"
        );
        ensure!(
            (key.len() == 1
                && key
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
                || ["Enter", "Comma", "Period", "Space", "Home", "End"].contains(key),
            "Unsupported shortcut key"
        );
        ensure!(
            !["Alt+F4", "Ctrl+Alt+Delete", "Ctrl+Space"].contains(&chord.as_str()),
            "Reserved system shortcut"
        );
        let signature = format!(
            "{}{}{}:{key}",
            modifiers.contains(&"Ctrl"),
            modifiers.contains(&"Alt"),
            modifiers.contains(&"Shift")
        );
        ensure!(
            used.insert(signature),
            "Two launcher actions use the same shortcut"
        );
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub integration: crate::vodka::Integration,
    pub paths: Paths,
    pub launch: LaunchOptions,
    pub preferences: Preferences,
    pub compatibility: settings::Values,
    #[serde(default = "default_shortcuts")]
    pub shortcuts: BTreeMap<String, String>,
    pub graphics_profiles: Vec<GraphicsProfile>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            integration: crate::vodka::Integration::default(),
            paths: Paths::default(),
            launch: LaunchOptions::default(),
            preferences: Preferences::default(),
            compatibility: settings::Values::new(),
            shortcuts: default_shortcuts(),
            graphics_profiles: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}
impl Config {
    pub fn initial(base: &Path) -> Self {
        let from_env = |name| {
            env::var_os(name).and_then(|v| {
                let v = v.to_str().map_or(v.as_os_str(), |s| {
                    std::ffi::OsStr::new(s.trim().trim_matches('"').trim())
                });
                (!v.is_empty()).then(|| PathBuf::from(v))
            })
        };
        let beside = env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_owned));
        let cwd = env::current_dir().ok();
        let places: Vec<_> = [beside.as_deref(), cwd.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        let game_dir = from_env("LARP_GAME_DIR")
            .or_else(|| {
                places
                    .iter()
                    .find(|p| p.join(GAME_EXE).is_file())
                    .map(|p| p.to_path_buf())
            })
            .unwrap_or_default();
        let larp_exe = from_env("ARGENLARP_VODKA_EXE")
            .or_else(|| from_env("ARGENLARP_RUNTIME_EXE"))
            .or_else(|| {
                crate::vodka::discover(
                    Path::new(""),
                    beside.as_deref().unwrap_or(Path::new("")),
                    cwd.as_deref().unwrap_or(Path::new("")),
                )
            })
            .unwrap_or_default();
        // Separate VODKA data/cache from historical ArgenLARP caches and saves.
        let runtime_data = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("ArgenLARP/VODKA/0.7.0"))
            .unwrap_or_else(|| base.join("runtime"));
        Self {
            paths: Paths {
                game_dir,
                larp_exe,
                game_exe: PathBuf::new(),
                data_dir: from_env("LARP_DATA_DIR").unwrap_or_else(|| runtime_data.join("data")),
                cache_dir: from_env("LARP_CACHE_DIR").unwrap_or_else(|| runtime_data.join("cache")),
                controls: from_env("LARP_MNK_BINDINGS").unwrap_or_default(),
                shader_replace: PathBuf::new(),
                pipeline_cache: from_env("LARP_PIPELINE_CACHE_DIR").unwrap_or_default(),
                dlss_dir: from_env("LARP_DLSS_PATH").unwrap_or_default(),
                fsr_dir: from_env("LARP_FSR_PATH").unwrap_or_default(),
                streamline_dir: from_env("LARP_STREAMLINE_DIR").unwrap_or_default(),
                sdl_dir: from_env("LARP_SDL_PATH").unwrap_or_default(),
                extra: BTreeMap::new(),
            },
            launch: LaunchOptions {
                profile: env::var_os("ARGENLARP_PROFILE")
                    .and_then(|v| v.into_string().ok())
                    .filter(|v| profile_names().contains(&v.as_str()))
                    .unwrap_or_else(|| "default".into()),
                ..LaunchOptions::default()
            },
            ..Self::default()
        }
    }
    pub fn load(base: &Path) -> Result<Self> {
        let file = base.join(CONFIG_FILE);
        match fs::read(&file) {
            Ok(bytes) => {
                let mut value: serde_json::Value = serde_json::from_slice(&bytes)
                    .with_context(|| format!("Reading {}", file.display()))?;
                migrate_legacy(&mut value);
                let config: Self = serde_json::from_value(value)?;
                config.validate()?;
                Ok(config)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::initial(base)),
            Err(e) => Err(e).with_context(|| format!("Opening {}", file.display())),
        }
    }
    pub fn apply_wrapper_request(&mut self) {
        let Some(profile) = env::var_os("ARGENLARP_PROFILE")
            .and_then(|v| v.into_string().ok())
            .filter(|v| profile_names().contains(&v.as_str()))
        else {
            return;
        };
        self.launch.profile = profile;
        if env::var_os("LARP_GAME_DIR").is_some_and(|v| !v.is_empty()) {
            self.paths.game_exe = PathBuf::new();
        }
        for (name, target) in [
            ("LARP_GAME_DIR", &mut self.paths.game_dir),
            ("ARGENLARP_RUNTIME_EXE", &mut self.paths.larp_exe),
            ("LARP_DATA_DIR", &mut self.paths.data_dir),
            ("LARP_CACHE_DIR", &mut self.paths.cache_dir),
            ("LARP_CONTROLS_INI", &mut self.paths.controls),
            ("LARP_SHADER_REPLACE", &mut self.paths.shader_replace),
        ] {
            if let Some(value) = env::var_os(name).filter(|v| !v.is_empty()) {
                *target = PathBuf::from(value);
            }
        }
    }
    pub fn save(&self, base: &Path) -> Result<()> {
        self.validate()?;
        let _lease = settings::write_lock(&base.join(CONFIG_FILE))?;
        let mut data = serde_json::to_vec_pretty(self)?;
        data.push(b'\n');
        let existing = base.join(CONFIG_FILE);
        if fs::read(&existing).is_ok_and(|before| before == data) {
            return Ok(());
        }
        let needs_migration_backup = fs::read(&existing)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|value| value.get("integration") != Some(&serde_json::to_value(crate::vodka::Integration::default()).unwrap()));
        if existing.is_file() && (needs_migration_backup || Self::load(base).is_err()) {
            // Saving after a corrupt/unsupported configuration must leave the
            // original bytes recoverable, including saves from quick controls.
            use std::io::Write;
            let mut backup = tempfile::Builder::new()
                .prefix("launcher-config-recovery-")
                .suffix(".json")
                .tempfile_in(base)?;
            backup.write_all(&fs::read(&existing)?)?;
            backup.as_file().sync_all()?;
            backup.keep()?;
        }
        settings::atomic_write(&base.join(CONFIG_FILE), &data)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.integration == crate::vodka::Integration::default(),
            "Unsupported VODKA integration schema or version"
        );
        crate::inherited::validate(&self.compatibility)?;
        for path in [
            &self.paths.game_dir, &self.paths.game_exe, &self.paths.larp_exe,
            &self.paths.data_dir, &self.paths.cache_dir, &self.paths.controls,
            &self.paths.shader_replace, &self.paths.pipeline_cache, &self.paths.dlss_dir,
            &self.paths.fsr_dir, &self.paths.streamline_dir, &self.paths.sdl_dir,
        ] {
            supported_drive(path)?;
        }
        for key in ["bindings", "mfgUnlocker"] {
            if let Some(value) = self.compatibility.get(key) { supported_drive(Path::new(value))?; }
        }
        validate_shortcuts(&self.shortcuts)?;
        ensure!(
            self.graphics_profiles.len() <= 32,
            "At most 32 graphics profiles are supported"
        );
        let mut profile_ids = std::collections::HashSet::new();
        for profile in &self.graphics_profiles {
            ensure!(
                !profile.id.is_empty() && profile.id.len() <= 80 && profile_ids.insert(&profile.id),
                "Invalid or duplicate graphics profile ID"
            );
            ensure!(
                !profile.name.trim().is_empty()
                    && profile.name.len() <= 80
                    && !profile.name.chars().any(char::is_control),
                "Profile names must contain 1–80 printable characters"
            );
            // Preserve old profiles, including unsupported keys; applying them
            // still validates every value against the selected VODKA schema.
            ensure!(profile.values.len() <= 256, "Profile has too many settings");
        }
        let p = &self.preferences;
        ensure!(
            p.accent.is_empty()
                || (p.accent.len() == 7
                    && p.accent.starts_with('#')
                    && p.accent[1..].bytes().all(|b| b.is_ascii_hexdigit())),
            "Accent must be a six-digit hex color"
        );
        ensure!(
            ["system", "reduced", "off"].contains(&p.motion.as_str()),
            "Unknown motion preference"
        );
        ensure!(
            ["ambient", "grid", "solid"].contains(&p.background.as_str()),
            "Unknown background preference"
        );
        ensure!(
            (80..=100).contains(&p.panel_opacity),
            "Panel opacity must be 80–100 percent"
        );
        let o = &self.launch;
        ensure!(["full", "balanced", "fast"].contains(&o.preparation_mode.as_str()), "Unknown preparation mode");
        ensure!(GAME_LANGUAGES.contains(&o.game_language.as_str()), "Choose a supported game language");
        ensure!(LAUNCHER_LANGUAGES.contains(&p.language.as_str()), "Choose a supported launcher language");
        ensure!(o.kept_mips_mb.is_none_or(|v| v <= 1_048_576), "Texture retention must be 0–1048576 MiB");
        ensure!(
            profile_names().contains(&o.profile.as_str()),
            "Choose a supported launcher profile"
        );
        ensure!(
            ["default", "series-s", "series-x"].contains(&o.console.as_str()),
            "Choose a supported console profile"
        );
        ensure!(
            ["default", "0", "mini", "1"].contains(&o.perf_overlay.as_str()),
            "Choose a supported HUD size"
        );
        ensure!(
            ["default", "windowed", "borderless"].contains(&o.display_mode.as_str()),
            "Choose a supported window mode"
        );
        ensure!(
            ["default", "ngx", "streamline"].contains(&o.fg_backend.as_str()),
            "Choose a supported FG backend"
        );
        ensure!(
            ["default", "J", "K", "L", "M", "E", "D", "C", "B", "A"]
                .contains(&o.dlss_preset.as_str()),
            "Choose a supported DLSS preset"
        );
        ensure!(
            ["info", "debug", "warn"].contains(&o.log_level.as_str()),
            "Choose a supported log level"
        );
        ensure!(
            ["default", "immediate", "deferred"].contains(&o.recording_mode.as_str()),
            "Unknown recording mode"
        );
        ensure!(
            ["celeste", "midnight", "light"].contains(&self.preferences.theme.as_str()),
            "Unknown Argenlarp theme"
        );
        ensure!(
            [90, 100, 110, 125].contains(&self.preferences.scale),
            "Choose a supported interface size"
        );
        ensure!(
            ["ask", "detach", "stop"].contains(&self.preferences.close_behavior.as_str()),
            "Unknown close behavior"
        );
        for (name, amount) in [("Stream", o.stream_budget), ("VRAM", o.card_budget)] {
            ensure!(
                amount.is_none_or(|v| (1..=1_048_576).contains(&v)),
                "{name} budget must be 1–1048576 MiB"
            );
        }
        ensure!(
            o.title_args.len() <= 64
                && o.title_args
                    .iter()
                    .all(|a| a.len() <= 4096 && !a.contains('\0')),
            "Invalid title arguments"
        );
        Ok(())
    }
    pub fn game_executable(&self) -> PathBuf {
        if self.paths.game_exe.as_os_str().is_empty() {
            self.paths.game_dir.join(GAME_EXE)
        } else {
            self.paths.game_exe.clone()
        }
    }
    pub fn validate_launch_paths(&self) -> Result<()> {
        self.validate()?;
        self.validate_data_paths()?;
        validate_path("larpExe", &self.paths.larp_exe)?;
        validate_path("gameDir", &self.paths.game_dir)?;
        validate_path("gameExe", &self.game_executable())?;
        let game = self.paths.game_dir.canonicalize()?;
        let runtime = self.paths.larp_exe.canonicalize()?;
        ensure!(
            !runtime.starts_with(&game),
            "Keep runtime/argenlarp.exe outside the original game installation"
        );
        ensure!(
            self.game_executable().canonicalize()?.parent() == Some(game.as_path()),
            "Game executable must be inside the selected installation folder"
        );
        for dir in [&self.paths.data_dir, &self.paths.cache_dir] {
            let resolved = writable_dir(dir)?;
            ensure!(
                !resolved.starts_with(&game),
                "Keep runtime data and caches outside the game installation"
            );
        }
        let data = writable_dir(&self.paths.data_dir)?;
        let cache = writable_dir(&self.paths.cache_dir)?;
        ensure!(
            !data.starts_with(&cache) && !cache.starts_with(&data),
            "Data and cache folders must be separate"
        );
        validate_path("controls", &self.paths.controls)?;
        validate_path("shaderReplace", &self.paths.shader_replace)?;
        for name in REQUIRED_FILES {
            ensure!(game.join(name).is_file(), "Missing game file: {name}");
        }
        Ok(())
    }
    /// Validate all output locations before a configuration write, without creating them.
    pub fn validate_data_paths(&self) -> Result<()> {
        for (key, path) in [
            ("pipelineCache", &self.paths.pipeline_cache),
            ("dlssDir", &self.paths.dlss_dir),
            ("fsrDir", &self.paths.fsr_dir),
            ("streamlineDir", &self.paths.streamline_dir),
            ("sdlDir", &self.paths.sdl_dir),
        ] {
            validate_path(key, path)?;
        }
        if !self.paths.pipeline_cache.as_os_str().is_empty() {
            let pipeline = writable_dir(&self.paths.pipeline_cache)?;
            let data = writable_dir(&self.paths.data_dir)?;
            ensure!(
                !pipeline.starts_with(&data) && !data.starts_with(&pipeline),
                "Pipeline cache and data folders must be separate"
            );
        }
        let data = writable_dir(&self.paths.data_dir)?;
        let cache = writable_dir(&self.paths.cache_dir)?;
        let settings = crate::compatibility::settings_path(self)?;
        let title = writable_dir(settings.parent().context("Settings file has no parent")?)?;
        ensure!(
            title.starts_with(&data),
            "Title data folder must remain inside the selected data directory (check junctions)"
        );
        if let Ok(meta) = settings.symlink_metadata() {
            ensure!(
                !meta.file_type().is_symlink(),
                "Settings file must not be a symbolic link"
            );
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                ensure!(
                    meta.file_attributes() & 0x400 == 0,
                    "Settings file must not be a reparse point"
                );
            }
        }
        ensure!(
            !data.starts_with(&cache) && !cache.starts_with(&data),
            "Data and cache folders must be separate"
        );
        if self.paths.game_dir.is_dir() {
            let game = self.paths.game_dir.canonicalize()?;
            ensure!(
                !data.starts_with(&game) && !cache.starts_with(&game),
                "Keep runtime data and caches outside the game installation"
            );
        }
        Ok(())
    }
}

/// Import old launcher preferences without changing the source file on load.
/// Unknown fields stay serialized at every level, so a save does not discard
/// controls owned by a newer launcher. Obsolete settings are never sent as flags.
fn migrate_legacy(value: &mut serde_json::Value) {
    let Some(root) = value.as_object_mut() else {
        return;
    };
    if root.get("integration").is_some_and(|value| value == &serde_json::json!({
        "configuration_schema": 1, "runtime_provider": "vodka", "runtime_version": "0.5.4",
        "runtime_commit": "901ec6ca149c3440dbd732abfc98f64d00438ffe"
    })) || root.get("integration").is_some_and(|value| value == &serde_json::json!({
        "configuration_schema": 1, "runtime_provider": "vodka", "runtime_version": "0.6.0",
        "runtime_commit": "88d765f726927340520885a15d95ec960cc3e2ce"
    })) || root.get("integration").is_some_and(|value| value == &serde_json::json!({
        "configuration_schema": 1, "runtime_provider": "vodka", "runtime_version": "0.7.0",
        "runtime_commit": "ad61e45734ef790fe2de3f16e425eb566e48fc2d"
    })) {
        root.insert("integration".into(), serde_json::to_value(crate::vodka::Integration::default()).unwrap());
    }
    let mut inherited = root
        .get("compatibility")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    if let Some(launch) = root.get_mut("launch").and_then(|v| v.as_object_mut()) {
        if let Some(v) = launch.get("perfOverlay").and_then(|v| v.as_bool()) {
            launch.insert("perfOverlay".into(), if v { "1" } else { "0" }.into());
        }
        for key in [
            "rt",
            "useMfgUnlocker",
            "mfgUnlocker",
            "subrenderWorkers",
            "dstorageCacheGb",
            "dlssInt8",
            "mipBias",
            "lazyPipelines",
            "ultimateEdition",
            "viceCityPack",
            "resolution",
        ] {
            if let Some(v) = launch.remove(key).filter(|v| !v.is_null()) {
                let text = match v {
                    serde_json::Value::Bool(v) => if v { "1" } else { "0" }.into(),
                    serde_json::Value::String(s) => s,
                    _ => v.to_string(),
                };
                if !text.is_empty() {
                    inherited.entry(key.to_owned()).or_insert(text.into());
                }
            }
        }
    }
    if let Some(bindings) = root
        .get_mut("paths")
        .and_then(|v| v.as_object_mut())
        .and_then(|p| p.remove("bindings"))
        .and_then(|v| v.as_str().map(str::to_owned))
        .filter(|v| !v.is_empty())
    {
        inherited
            .entry("bindings".to_owned())
            .or_insert(bindings.into());
    }
    root.insert("compatibility".into(), inherited.into());
}

pub const REQUIRED_FILES: &[&str] = &[
    "common.rpf",
    "data.rpf",
    "shaders.rpf",
    "textures.rpf",
    "levels.rpf",
    "script.rpf",
];

pub const fn profile_names() -> [&'static str; 9] {
    [
        "default",
        "performance",
        "quality",
        "series-s-kbm",
        "series-x-kbm",
        "series-s-xbox",
        "series-x-xbox",
        "series-s-playstation",
        "series-x-playstation",
    ]
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathStatus {
    pub key: &'static str,
    pub valid: bool,
    pub message: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installation {
    pub ready: bool,
    pub paths: Vec<PathStatus>,
    pub missing_files: Vec<String>,
    pub message: String,
}
pub fn installation(config: &Config) -> Installation {
    let paths = [
        ("gameDir", &config.paths.game_dir),
        ("gameExe", &config.game_executable()),
        ("larpExe", &config.paths.larp_exe),
        ("dataDir", &config.paths.data_dir),
        ("cacheDir", &config.paths.cache_dir),
        ("controls", &config.paths.controls),
        ("shaderReplace", &config.paths.shader_replace),
        ("pipelineCache", &config.paths.pipeline_cache),
        ("dlssDir", &config.paths.dlss_dir),
        ("fsrDir", &config.paths.fsr_dir),
        ("streamlineDir", &config.paths.streamline_dir),
        ("sdlDir", &config.paths.sdl_dir),
    ]
    .into_iter()
    .map(|(key, path)| {
        let result = validate_path(key, path);
        PathStatus {
            key,
            valid: result.is_ok(),
            message: result
                .err()
                .map_or_else(|| "Validated".into(), |e| format!("{e:#}")),
        }
    })
    .collect();
    let missing_files = REQUIRED_FILES
        .iter()
        .filter(|name| !config.paths.game_dir.join(name).is_file())
        .map(|s| (*s).into())
        .collect();
    let result = config
        .validate_launch_paths()
        .and_then(|_| crate::vodka::verify(&config.paths.larp_exe, true).map(|_| ()));
    Installation {
        ready: result.is_ok(),
        paths,
        missing_files,
        message: result.err().map_or_else(
            || "Installation validated; game assets were only read.".into(),
            |e| format!("{e:#}"),
        ),
    }
}

/// Check the PE signature and AMD64 machine without loading or executing a file.
fn validate_pe(path: &Path) -> Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(path)?;
    let mut dos = [0u8; 64];
    file.read_exact(&mut dos)
        .context("Executable has an incomplete DOS header")?;
    ensure!(&dos[..2] == b"MZ", "Executable is not a Windows PE image");
    let offset = u32::from_le_bytes(dos[60..64].try_into()?);
    ensure!(
        (64..=16 * 1024 * 1024).contains(&offset),
        "Invalid PE header offset"
    );
    file.seek(SeekFrom::Start(offset as u64))?;
    let mut pe = [0u8; 6];
    file.read_exact(&mut pe)?;
    ensure!(
        &pe[..4] == b"PE\0\0" && pe[4..6] == [0x64, 0x86],
        "Select a Windows x64 executable"
    );
    Ok(())
}

pub fn absolute(path: &Path) -> Result<PathBuf> {
    supported_drive(path)?;
    ensure!(path.is_absolute(), "Choose an absolute path");
    Ok(path.to_owned())
}

fn supported_drive(path: &Path) -> Result<()> {
    #[cfg(windows)]
    if !path.as_os_str().is_empty() {
        use std::path::Prefix;
        let drive = match path.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(letter.to_ascii_uppercase()),
                _ => None,
            },
            _ => None,
        };
        ensure!(path.is_absolute() && matches!(drive, Some(b'C' | b'D')), "Choose an absolute physical C: or D: path");
    }
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}
pub fn writable_dir(path: &Path) -> Result<PathBuf> {
    let path = absolute(path)?;
    ensure!(
        !path.components().any(|c| matches!(c, Component::ParentDir)),
        "Folder paths cannot contain .."
    );
    let existing = path
        .ancestors()
        .find(|p| p.exists())
        .context("This drive does not exist")?;
    let resolved = existing.canonicalize()?;
    ensure!(resolved.is_dir(), "{} is a file", existing.display());
    ensure!(
        !resolved.ancestors().any(|p| p.join(".larp-root").is_file()),
        "Keep runtime data outside the Argenlarp source tree"
    );
    ensure!(
        !resolved.ancestors().any(|p| p.join(GAME_EXE).is_file()),
        "Keep writable launcher/runtime folders outside original game installations"
    );
    Ok(resolved.join(path.strip_prefix(existing)?))
}
pub fn validate_path(key: &str, path: &Path) -> Result<()> {
    match key {
        "gameDir" => {
            ensure!(
                absolute(path)?.is_dir(),
                "Choose a game installation folder"
            );
        }
        "larpExe" | "gameExe" => {
            ensure!(
                absolute(path)?.is_file()
                    && path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("exe")),
                "Choose an existing .exe file"
            );
            if key == "larpExe" {
                ensure!(
                    path.file_name()
                        .is_some_and(|p| p.eq_ignore_ascii_case(crate::vodka::EXECUTABLE)),
                    "Choose the VODKA-derived runtime/argenlarp.exe with ArgenLARP F10"
                );
            }
            validate_pe(path)?;
        }
        "dataDir" | "cacheDir" => {
            writable_dir(path)?;
        }
        "mfgUnlocker" => {
            ensure!(
                absolute(path)?.is_file()
                    && path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("dll")),
                "Choose an existing MFG-Unlocker DLL"
            );
            validate_pe(path)?;
        }
        "controls" => {
            ensure!(
                path.as_os_str().is_empty()
                    || (absolute(path)?.is_file()
                        && path
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("ini"))),
                "Choose an existing controls.ini file"
            );
        }
        "shaderReplace" => {
            if !path.as_os_str().is_empty() {
                ensure!(
                    absolute(path)?.is_dir()
                        && fs::read_dir(path)?.flatten().any(|e| e
                            .path()
                            .extension()
                            .is_some_and(|x| x.eq_ignore_ascii_case("dxil"))),
                    "Choose compiled shader-replace files (.dxil), not HLSL sources"
                );
            }
        }
        "pipelineCache" => {
            if !path.as_os_str().is_empty() {
                writable_dir(path)?;
            }
        }
        "dlssDir" | "fsrDir" | "streamlineDir" | "sdlDir" => {
            if !path.as_os_str().is_empty() {
                let marker = match key {
                    "dlssDir" => "nvngx_dlss.dll",
                    "fsrDir" => "amd_fidelityfx_loader_dx12.dll",
                    "streamlineDir" => "sl.interposer.dll",
                    _ => "SDL3.dll",
                };
                ensure!(
                    absolute(path)?.is_dir() && path.join(marker).is_file(),
                    "Choose a directory containing {marker}"
                );
            }
        }
        _ => anyhow::bail!("Unknown path field"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(windows)]
    fn physical_drive_paths_roundtrip_and_aliases_cannot_be_saved() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.paths.data_dir = PathBuf::from("C:/ArgenLARP data/Córdoba 漢字");
        config.paths.cache_dir = PathBuf::from("D:/ArgenLARP cache");
        config.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), config);
        let original = fs::read(dir.path().join(CONFIG_FILE)).unwrap();
        for drive in ['R', 'S', 'E'] {
            config.paths.cache_dir = PathBuf::from(format!("{drive}:/unsupported/cache"));
            assert!(config.save(dir.path()).is_err());
            assert!(absolute(&config.paths.cache_dir).is_err());
            assert_eq!(fs::read(dir.path().join(CONFIG_FILE)).unwrap(), original);
        }
        assert!(supported_drive(Path::new(r"\\?\D:\ArgenLARP data")).is_ok());
        assert!(supported_drive(Path::new(&format!(r"\\?\{}:\cache", 'R'))).is_err());
        assert!(supported_drive(Path::new("C:relative-cache")).is_err());
        assert!(supported_drive(Path::new(r"\relative-cache")).is_err());
    }
    #[test]
    fn missing_optional_directory_fails_without_creating_or_replacing_data() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing optional runtime");
        let sentinel = dir.path().join("preserved.ini");
        fs::write(&sentinel, b"original settings").unwrap();
        assert!(validate_path("dlssDir", &missing).is_err());
        assert!(!missing.exists());
        assert_eq!(fs::read(sentinel).unwrap(), b"original settings");
        assert!(validate_path("dlssDir", Path::new("")).is_ok());
    }
    #[test]
    fn legacy_import_is_explicit_bounded_and_never_rewrites_its_source() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join(CONFIG_FILE);
        let original = br#"{"paths":{"larpExe":"C:/VODKA/vodka.exe","unknown":"keep"},"launch":{"perfOverlay":true,"rt":"off"},"theme":{"preset":"ember"}}"#;
        fs::write(&source, original).unwrap();
        let imported = import_legacy(&source).unwrap();
        assert_eq!(imported.compatibility["rt"], "off");
        assert_eq!(imported.launch.perf_overlay, "1");
        assert_eq!(imported.paths.extra["unknown"], "keep");
        assert_eq!(imported.extra["theme"]["preset"], "ember");
        assert_eq!(fs::read(source).unwrap(), original);
    }
    #[test]
    fn legacy_options_migrate_once_and_unrelated_json_survives() {
        let t = tempfile::tempdir().unwrap();
        let original = r#"{"paths":{"bindings":"C:/bindings.ini","futurePath":"keep"},"launch":{"console":"series-s","skipIntro":true,"perfOverlay":true,"dlssInt8":"m-perf","subrenderWorkers":12,"futureFlag":17},"future":{"keep":true}}"#;
        fs::write(t.path().join(CONFIG_FILE), original).unwrap();
        let mut c = Config::load(t.path()).unwrap();
        assert_eq!(c.launch.console, "series-s");
        assert!(c.launch.skip_intro);
        assert_eq!(c.launch.perf_overlay, "1");
        assert_eq!(c.compatibility["dlssInt8"], "m-perf");
        assert_eq!(c.compatibility["subrenderWorkers"], "12");
        assert_eq!(c.compatibility["bindings"], "C:/bindings.ini");
        assert_eq!(
            fs::read_to_string(t.path().join(CONFIG_FILE)).unwrap(),
            original
        );
        c.compatibility.clear();
        c.save(t.path()).unwrap();
        let saved = Config::load(t.path()).unwrap();
        assert!(saved.compatibility.is_empty());
        assert_eq!(saved.paths.extra["futurePath"], "keep");
        assert_eq!(saved.launch.extra["futureFlag"], 17);
        assert_eq!(saved.extra["future"]["keep"], true);
    }
    #[test]
    fn config_roundtrip_and_invalid_write_preserves_existing() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Config::initial(dir.path());
        c.launch.console = "series-s".into();
        c.preferences.theme = "light".into();
        c.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), c);
        c.launch.card_budget = Some(0);
        assert!(c.save(dir.path()).is_err());
        assert_eq!(Config::load(dir.path()).unwrap().launch.card_budget, None);
    }
    #[test]
    fn previous_pinned_integration_migrates_without_losing_profiles_paths_or_original_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let mut old = serde_json::to_value(Config::default()).unwrap();
        old["integration"] = serde_json::json!({"configuration_schema":1,"runtime_provider":"vodka",
            "runtime_version":"0.5.4","runtime_commit":"901ec6ca149c3440dbd732abfc98f64d00438ffe"});
        old["paths"]["dataDir"] = "C:/retained/data".into();
        old["launch"]["profile"] = "series-s-kbm".into();
        old["future"] = serde_json::json!({"keep":true});
        let original = serde_json::to_vec(&old).unwrap();
        fs::write(dir.path().join(CONFIG_FILE), &original).unwrap();
        let config = Config::load(dir.path()).unwrap();
        assert_eq!(fs::read(dir.path().join(CONFIG_FILE)).unwrap(), original);
        assert_eq!(config.paths.data_dir, Path::new("C:/retained/data"));
        assert_eq!(config.launch.profile, "series-s-kbm");
        assert_eq!(config.extra["future"]["keep"], true);
        config.save(dir.path()).unwrap();
        let backup = fs::read_dir(dir.path()).unwrap().flatten().find(|p| p.file_name().to_string_lossy().starts_with("launcher-config-recovery-")).unwrap();
        assert_eq!(fs::read(backup.path()).unwrap(), original);
        let mut bad = old;
        bad["integration"]["runtime_commit"] = "unknown".into();
        fs::write(dir.path().join(CONFIG_FILE), serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(Config::load(dir.path()).is_err());
    }
    #[test]
    fn preferences_migrate_and_shortcut_conflicts_are_rejected() {
        let mut config: Config =
            serde_json::from_str(r#"{"preferences":{"theme":"light"}}"#).unwrap();
        assert_eq!(config.preferences.motion, "system");
        assert_eq!(config.shortcuts["launch"], "Ctrl+Enter");
        config.shortcuts.insert("Play".into(), "Ctrl+Enter".into());
        assert!(config.validate().is_err());
        config.shortcuts = default_shortcuts();
        config.shortcuts.insert("launch".into(), "Alt+F10".into());
        assert!(
            config.validate().is_err(),
            "Native VODKA F10 can never be a launcher shortcut"
        );
        config.shortcuts = default_shortcuts();
        config.preferences.accent = "url(unsafe)".into();
        assert!(config.validate().is_err());
    }
    #[test]
    fn first_vodka_save_preserves_the_complete_legacy_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let original = br#"{"paths":{"larpExe":"C:/old/larp.exe"},"launch":{"recordingMode":"deferred"},"future":{"keep":true}}"#;
        fs::write(dir.path().join(CONFIG_FILE), original).unwrap();
        let config = Config::load(dir.path()).unwrap();
        config.save(dir.path()).unwrap();
        let backup = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .find(|p| {
                p.file_name()
                    .to_string_lossy()
                    .starts_with("launcher-config-recovery-")
            })
            .unwrap();
        assert_eq!(fs::read(backup.path()).unwrap(), original);
        assert_eq!(config.paths.larp_exe, Path::new("C:/old/larp.exe"));
        assert_eq!(config.launch.recording_mode, "deferred");
    }
    #[test]
    fn unknown_compatibility_values_survive_without_becoming_runtime_flags() {
        let temp = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config
            .compatibility
            .insert("futureOption".into(), "preserved".into());
        config.save(temp.path()).unwrap();
        let loaded = Config::load(temp.path()).unwrap();
        assert_eq!(loaded.compatibility["futureOption"], "preserved");
        let plan = crate::compatibility::plan(&loaded, Path::new("."), crate::process::Kind::Play)
            .unwrap();
        assert!(plan.ensure_supported().is_err());
        assert!(
            plan.notices
                .iter()
                .any(|notice| notice.key == "futureOption" && notice.blocking)
        );
    }
    #[test]
    fn no_default_paths_point_inside_game_assets() {
        let dir = tempfile::tempdir().unwrap();
        let c = Config::initial(dir.path());
        assert_ne!(c.paths.data_dir, c.paths.game_dir.join("data"));
        assert_eq!(c.launch, LaunchOptions::default());
    }

    #[test]
    fn replacing_corrupt_configuration_keeps_its_original_bytes() {
        let t = tempfile::tempdir().unwrap();
        let bytes = b"{ broken user settings";
        fs::write(t.path().join(CONFIG_FILE), bytes).unwrap();
        assert!(Config::load(t.path()).is_err());
        Config::initial(t.path()).save(t.path()).unwrap();
        let recovered = fs::read_dir(t.path())
            .unwrap()
            .flatten()
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("launcher-config-recovery-")
            })
            .unwrap();
        assert_eq!(fs::read(recovered.path()).unwrap(), bytes);
        assert!(Config::load(t.path()).is_ok());
    }
    #[test]
    fn traversal_and_overlapping_output_paths_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(writable_dir(&dir.path().join("../cache")).is_err());
        let game = dir.path().join("game");
        fs::create_dir(&game).unwrap();
        fs::copy(std::env::current_exe().unwrap(), game.join(GAME_EXE)).unwrap();
        let exe = dir.path().join("argenlarp.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let c = Config {
            paths: Paths {
                game_dir: game.clone(),
                larp_exe: exe,
                data_dir: game.join("data"),
                cache_dir: dir.path().join("cache"),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(
            c.validate_launch_paths()
                .unwrap_err()
                .to_string()
                .contains("outside")
        );
    }
    #[test]
    fn unicode_installation_validation_never_changes_game_files() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("Córdoba & sol 漢字");
        fs::create_dir(&game).unwrap();
        fs::copy(std::env::current_exe().unwrap(), game.join(GAME_EXE)).unwrap();
        let exe = dir.path().join("argenlarp.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        for name in REQUIRED_FILES {
            fs::write(game.join(name), b"archive fixture").unwrap();
        }
        let mut c = Config {
            paths: Paths {
                game_dir: game.clone(),
                larp_exe: exe,
                data_dir: dir.path().join("data"),
                cache_dir: dir.path().join("cache"),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(c.validate_launch_paths().is_ok());
        assert!(
            !installation(&c).ready,
            "A renamed test executable is not a verified VODKA installation"
        );
        assert!(!c.paths.data_dir.exists());
        assert!(!c.paths.cache_dir.exists());
        for name in REQUIRED_FILES {
            assert_eq!(fs::read(game.join(name)).unwrap(), b"archive fixture");
        }
        fs::remove_file(game.join("shaders.rpf")).unwrap();
        assert!(!installation(&c).ready);
        assert!(
            installation(&c)
                .missing_files
                .contains(&"shaders.rpf".into())
        );
        c.paths.data_dir = game.join("data");
        assert!(c.validate_data_paths().is_err());
        c.paths.data_dir = dir.path().join("cache/saves");
        assert!(c.validate_data_paths().is_err());
        assert!(validate_path("larpExe", &game.join(GAME_EXE)).is_err());
        fs::write(dir.path().join("invalid.exe"), b"not executable").unwrap();
        assert!(validate_path("gameExe", &dir.path().join("invalid.exe")).is_err());
    }
}
