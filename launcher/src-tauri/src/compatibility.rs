//! ArgenLARP launcher boundary for the VODKA v0.7.0-derived F10 runtime.
use crate::{config::Config, process::Kind, settings};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

// Share the actual runtime's manifest parser, including its missing/invalid-ID
// fallback to zero. This module has no dependency on the renderer or the menu.
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../../argenlarp-integration/runtime-extreme/runtime.rs"]
mod runtime;

pub fn settings_path(config: &Config) -> Result<PathBuf> {
    let exe = config.game_executable();
    let manifest = exe
        .parent()
        .unwrap_or(Path::new("."))
        .join("MicrosoftGame.config");
    let manifest = match fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("Reading {}", manifest.display())),
    };
    let title = runtime::Title::from_manifest(&manifest);
    Ok(config
        .paths
        .data_dir
        .join(format!("{:08X}", title.id))
        .join("settings.ini"))
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub key: String,
    pub status: &'static str,
    pub message: String,
    pub blocking: bool,
}

#[derive(Debug)]
pub struct Plan {
    pub arguments: Vec<OsString>,
    pub environment: BTreeMap<String, OsString>,
    pub settings_path: PathBuf,
    pub notices: Vec<Notice>,
}
impl Plan {
    pub fn ensure_supported(&self) -> Result<()> {
        let blocked: Vec<_> = self
            .notices
            .iter()
            .filter(|n| n.blocking)
            .map(|n| n.message.as_str())
            .collect();
        ensure!(
            blocked.is_empty(),
            "Cannot apply selected options:\n{}",
            blocked.join("\n")
        );
        Ok(())
    }
    fn note(
        &mut self,
        key: &str,
        status: &'static str,
        message: impl Into<String>,
        blocking: bool,
    ) {
        self.notices.push(Notice {
            key: key.into(),
            status,
            message: message.into(),
            blocking,
        });
    }
    fn env(&mut self, key: &str, value: impl Into<OsString>) {
        self.environment.insert(key.into(), value.into());
    }
}

pub fn plan(config: &Config, root: &Path, kind: Kind) -> Result<Plan> {
    config.validate()?;
    let p = &config.paths;
    let o = &config.launch;
    let mut plan = Plan {
        arguments: vec![],
        environment: BTreeMap::new(),
        settings_path: settings_path(config)?,
        notices: vec![],
    };
    for (key, value) in [("NO_COLOR", "1"), ("LARP_LOG", &o.log_level)] {
        plan.env(key, value);
    }
    for (key, value) in [
        ("LARP_GAME_DIR", &p.game_dir),
        ("LARP_DATA_DIR", &p.data_dir),
        ("LARP_CACHE_DIR", &p.cache_dir),
    ] {
        plan.env(key, value.as_os_str());
    }
    let shader_folder = root.join("shader-replace");
    plan.env("LARP_SHADER_REPLACE", shader_folder.as_os_str());
    if !p.shader_replace.as_os_str().is_empty() && p.shader_replace != shader_folder {
        plan.note("shaderReplace", "BLOCKED", "Custom shader replacements are retained but unavailable in this derived build. Clear this path to use the verified upstream shaders.", true);
    }
    for (key, path) in [
        ("LARP_PIPELINE_CACHE_DIR", &p.pipeline_cache),
        ("LARP_DLSS_PATH", &p.dlss_dir),
        ("LARP_FSR_PATH", &p.fsr_dir),
        ("LARP_STREAMLINE_DIR", &p.streamline_dir),
        ("LARP_SDL_PATH", &p.sdl_dir),
    ] {
        if !path.as_os_str().is_empty() {
            plan.env(key, path.as_os_str());
        }
    }
    // Libraries are owned by the runtime installation, never written into the game.
    for (sub, marker, key) in [
        ("dlss", "nvngx_dlss.dll", "LARP_DLSS_PATH"),
        ("fsr", "amd_fidelityfx_loader_dx12.dll", "LARP_FSR_PATH"),
        ("streamline", "sl.interposer.dll", "LARP_STREAMLINE_DIR"),
        ("xess", "libxess.dll", "LARP_XESS_PATH"),
    ] {
        let dir = root.join(sub);
        if !plan.environment.contains_key(key) && dir.join(marker).is_file() {
            plan.env(key, dir.into_os_string());
        }
    }
    match kind {
        Kind::Shaders => {
            plan.arguments = vec![
                "prepare-shaders".into(),
                p.game_dir.as_os_str().into(),
                "--prepare-mode".into(),
                o.preparation_mode.as_str().into(),
            ];
        }
        Kind::Inspect => plan.arguments.push("config".into()),
        Kind::Play => {
            if o.collect_telemetry {
                plan.note("collectTelemetry", "IMPLEMENTED", "Source-frame intervals are written by a bounded background recorder. Native FPS remains separate from observed presents. GPU timestamp profiling is unavailable in this build.", false);
            }
            if o.recording_mode != "default" {
                plan.env("LARP_DEFER_LISTS", if o.recording_mode == "deferred" { "1" } else { "0" });
            }
            if o.fg_backend != "default" {
                plan.note("fgBackend", "BLOCKED", "VODKA v0.7.0 selects its own frame-generation backend. Clear the legacy ArgenLARP NGX/Streamline override.", true);
            }
            apply_profile(&o.profile, &mut plan);
            plan.arguments = vec![
                "run".into(),
                config.game_executable().into_os_string(),
                "--execute".into(),
            ];
            let console = profile_console(&o.profile).unwrap_or(o.console.as_str());
            if console != "default" {
                plan.arguments.extend(["--console".into(), console.into()]);
            }
            for (flag, value) in [
                ("--stream-budget", o.stream_budget),
                ("--card-budget", o.card_budget),
            ] {
                if let Some(value) = value {
                    plan.arguments
                        .extend([flag.into(), value.to_string().into()]);
                }
            }
            if !o.title_args.is_empty() {
                plan.arguments.push("--".into());
                plan.arguments
                    .extend(o.title_args.iter().map(OsString::from));
            }
            if !p.controls.as_os_str().is_empty() {
                if p.controls
                    .file_name()
                    .is_some_and(|p| p.eq_ignore_ascii_case("controls.ini"))
                {
                    plan.note("controls", "BLOCKED", "ArgenLARP controls.ini is incompatible with VODKA bindings.ini. The original file remains untouched; clear the path to let VODKA create isolated native bindings.", true);
                } else {
                    plan.env("LARP_MNK_BINDINGS", p.controls.as_os_str());
                }
            } else {
                let bindings = config
                    .compatibility
                    .get("bindings")
                    .filter(|v| !v.is_empty() && *v != "default")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| p.data_dir.join("bindings.ini"));
                plan.env("LARP_MNK_BINDINGS", bindings.as_os_str());
            }
            // Explicit selections override menu.ini; default leaves it alone.
            for (key, value) in [
                ("LARP_PERF_OVERLAY", &o.perf_overlay),
                ("LARP_DISPLAY_MODE", &o.display_mode),
                ("LARP_DLSS_PRESET", &o.dlss_preset),
            ] {
                if value != "default" {
                    plan.env(key, value);
                }
            }
            for (key, value) in [
                ("LARP_SKIP_INTRO", o.skip_intro),
                ("LARP_HIDE_PIPELINE_BANNER", o.hide_pipeline_banner),
                ("LARP_D3D12_DRED", o.dred),
                ("LARP_NO_MODS", o.no_mods),
            ] {
                if value {
                    plan.env(key, "1");
                }
            }
            if o.game_language != "auto" { plan.env("LARP_GAME_LANGUAGE", &o.game_language); }
            else if let Some(locale) = settings::legacy_game_language(&settings::read_optional(&plan.settings_path)?) {
                if locale != "auto" { plan.env("LARP_GAME_LANGUAGE", locale); }
                plan.note("gameLanguage", "IMPLEMENTED", "The retained language entry supplies the game language. An explicit Game Language selection overrides it.", false);
            }
            if let Some(mb) = o.kept_mips_mb { plan.env("LARP_KEPT_MIPS_MB", mb.to_string()); }
            // Older VODKA-only INI entries must also be explicit: preserving
            // their text without reporting ignored effects would be misleading.
            let stored = settings::inherited_values(&plan.settings_path)?;
            let mut effective = config.clone();
            for (key, value) in stored {
                effective.compatibility.entry(key).or_insert(value);
            }
            inherited(&effective, &mut plan)?;
            if effective
                .compatibility
                .get("resolution")
                .is_some_and(|v| v != "default")
            {
                plan.env("ARGENLARP_LEGACY_RESOLUTION", "1");
                plan.note("resolution", "PARTIALLY IMPLEMENTED", "A legacy launch-resolution override takes precedence over the INI. Reset Resolution (legacy launch override) to Runtime default to use Quick settings.", false);
            }
            let values = settings::load(&plan.settings_path)?;
            for warning in settings::snapshot(&plan.settings_path)?.warnings {
                plan.note("storedSettings", "BLOCKED", warning, true);
            }
            for def in settings::SETTINGS.iter().filter(|def| def.at_launch()) {
                if let Some(value) = values.get(def.key).filter(|_| {
                    !effective
                        .compatibility
                        .get("resolution")
                        .is_some_and(|v| v != "default")
                }) {
                    plan.env(
                        def.env.context("Launch setting has no environment key")?,
                        value,
                    );
                }
            }
            if values.get("frame_generator").is_some_and(|v| v == "xess")
                && let Some(multiplier) = values
                    .get("frame_generation")
                    .and_then(|v| v.strip_suffix('x'))
            {
                plan.env("LARP_XESS_FG", multiplier);
            }
            crate::vodka::validate_graphics(&values)?;
            if values.get("upscaler").is_some_and(|v| v == "off")
                && values.get("frame_generation").is_some_and(|v| v != "off")
            {
                plan.note("frame_generation", "PARTIALLY IMPLEMENTED", "Frame generation needs an active upscaler. The selected values are preserved; enable DLSS, FSR or DittoSR before starting.", true);
            }
            if values.get("frame_generator").is_some_and(|v| v == "fsr")
                && values
                    .get("frame_generation")
                    .is_some_and(|v| matches!(v.as_str(), "3x" | "4x" | "5x" | "6x"))
            {
                plan.note("frame_generation", "PARTIALLY IMPLEMENTED", "FSR and DittoSR generate one intermediate frame (2x); the selected multiplier is preserved, but this backend cannot apply it.", true);
            }
            if o.log_level == "debug" {
                plan.note("logLevel", "PARTIALLY IMPLEMENTED", "Debug logging requires a VODKA diagnostics build; this release may filter it out.", false);
            }
        }
    }
    Ok(plan)
}

fn profile_console(profile: &str) -> Option<&'static str> {
    match profile {
        "performance" | "series-s-kbm" | "series-s-xbox" | "series-s-playstation" => {
            Some("series-s")
        }
        "quality" | "series-x-kbm" | "series-x-xbox" | "series-x-playstation" => Some("series-x"),
        _ => None,
    }
}

fn apply_profile(profile: &str, plan: &mut Plan) {
    let mnk = match profile {
        "series-s-kbm" | "series-x-kbm" => "1",
        "series-s-xbox" | "series-x-xbox" | "series-s-playstation" | "series-x-playstation" => "0",
        _ => return,
    };
    plan.env("LARP_MNK", mnk);
    plan.note("profile", "IMPLEMENTED", "Console and native keyboard/mouse enablement map to VODKA. Gamepad prompts and camera preferences follow VODKA's native detection and bindings.ini; PlayStation triggers remain automatic.", false);
}

fn inherited(config: &Config, plan: &mut Plan) -> Result<()> {
    for (key, value) in &config.compatibility {
        if value == "default" {
            continue;
        }
        if let Some(def) = settings::SETTINGS
            .iter()
            .find(|def| def.key == key && !def.at_launch())
        {
            ensure!(
                def.choices.iter().any(|choice| choice.text == value),
                "Unsupported VODKA value for {key}"
            );
            plan.note(key, "BLOCKED", format!("{key} has a native VODKA graphics control. Reset this legacy override and use Graphics so F10 remains authoritative."), true);
            continue;
        }
        let mut blocked = None;
        match key.as_str() {
            "subrenderWorkers" => {
                let n: u8 = value.parse()?;
                if (5..=8).contains(&n) {
                    plan.env("LARP_SUBRENDER_WORKERS", value);
                    plan.note(key, "PARTIALLY IMPLEMENTED", "Subrender Workers applies only to game builds with a matching recording-thread hook; Argenlarp supports 5–8 workers.", false);
                } else {
                    blocked = Some(
                        "Subrender Workers: this runtime supports 5–8, not the selected count. The original 1–16 choices remain saved.",
                    );
                }
            }
            "dstorageCacheGb" => plan.env("LARP_DSTORAGE_CACHE_GB", value),
            "resolution" => plan.env("LARP_RESOLUTION", value),
            "controls" => plan.env("LARP_MNK", if value == "pad" { "0" } else { "1" }),
            "prompts" | "vehicleAutoCenter" => {
                blocked = Some(
                    "This value belongs to VODKA bindings.ini and native F10 Controls. Reset the legacy override and edit it there; obsolete ArgenLARP environment flags are not forwarded.",
                )
            }
            "bindings" if value.is_empty() => {}
            "bindings" => {
                crate::config::validate_path("controls", Path::new(value))?;
                plan.env("LARP_MNK_BINDINGS", value);
            }
            "hdr" => {
                plan.env("LARP_HDR", if value == "on" { "1" } else { "0" });
                plan.note(key, "PARTIALLY IMPLEMENTED", "HDR10 is requested at startup. Windows HDR and display support determine whether HDR activates or the runtime falls back to SDR.", false);
            }
            "useMfgUnlocker" if value == "0" => {}
            "useMfgUnlocker" => {
                blocked = Some(
                    "MFG-Unlocker loads an external DLL into VODKA. It is unavailable in this non-invasive integration; use native supported hardware frame generation.",
                )
            }
            "mfgUnlocker" if !value.is_empty() => {
                let path = Path::new(value);
                crate::config::validate_path("mfgUnlocker", path)?;
                if config.launch.no_mods
                    || config
                        .compatibility
                        .get("useMfgUnlocker")
                        .is_some_and(|v| v == "0")
                {
                    blocked = Some(
                        "Custom MFG-Unlocker DLL conflicts with Disable runtime mods or Built-in MFG-Unlocker Off.",
                    );
                } else {
                    blocked = Some(
                        "External MFG DLL loading is unavailable in the non-invasive VODKA integration.",
                    );
                }
            }
            "rt" => plan.env("LARP_RT", value),
            "dlssInt8" if value == "off" => {}
            "lazyPipelines" => plan.env("LARP_LAZY_PIPELINES", value),
            "ultimateEdition" | "viceCityPack" if value == "0" => {}
            "depth_of_field" | "vignette" | "aim_vignette" | "dark_edges" | "heat_haze"
                if value == "on" => {}
            "ray_reconstruction" if value == "off" => {}
            "dlssInt8" => {
                blocked = Some(
                    "DLSS INT8 Acceleration: ArgenLARP has no INT8 package loader or precision-selection consumer. This legacy setting cannot be applied.",
                )
            }
            "mipBias" => plan.env("LARP_MIP_BIAS", value),
            "ultimateEdition" | "viceCityPack" => {
                blocked = Some(
                    "Entitlement overrides are unavailable in Argenlarp. The launcher preserves this selection and does not fabricate content ownership.",
                )
            }
            "upscaler_sharpener" => {
                blocked = Some(
                    "DLSS sharpener: ArgenLARP uses NIS for DLSS sharpening. The legacy RCAS/CAS selectors are not implemented in this runtime.",
                )
            }
            "ray_reconstruction" => {
                blocked = Some(
                    "Ray Reconstruction: this runtime has no DLSS RR hook or denoiser replacement. Loading nvngx_dlssd.dll alone cannot implement it.",
                )
            }
            "depth_of_field" | "vignette" | "aim_vignette" | "dark_edges" | "heat_haze" => {
                blocked = Some(
                    "This legacy screen-effect override needs shader or title hooks absent from this runtime; its selected value is preserved without sending an obsolete flag.",
                )
            }
            "mfgUnlocker" => {}
            _ => {
                plan.note(key, "BLOCKED", "This preserved configuration option has no known runtime consumer. Review or remove it in the configuration file before launching.", true);
            }
        }
        if let Some(reason) = blocked {
            plan.note(key, "BLOCKED", reason, true);
        }
    }
    if config.launch.no_mods
        && config
            .compatibility
            .get("useMfgUnlocker")
            .is_some_and(|v| v == "1")
    {
        plan.note("useMfgUnlocker", "BLOCKED", "Built-in MFG-Unlocker On conflicts with Disable runtime mods; choose which behavior to apply.", true);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_profiles_map_only_supported_console_and_mnk_interfaces() {
        for profile in crate::config::profile_names() {
            let mut config = Config::default();
            config.launch.profile = profile.into();
            let plan = plan(&config, Path::new("."), Kind::Play).unwrap();
            plan.ensure_supported().unwrap();
            let args: Vec<_> = plan.arguments.iter().map(|s| s.to_string_lossy()).collect();
            assert_eq!(args[0], "run");
            if profile != "default" {
                assert!(
                    args.windows(2).any(|p| p[0] == "--console"
                        && ["series-s", "series-x"].contains(&p[1].as_ref()))
                );
            }
            assert!(!plan.environment.contains_key("LARP_CONTROLS_INI"));
            assert!(!plan.environment.contains_key("LARP_DEFER_LISTS"));
        }
    }
    #[test]
    fn settings_follow_the_same_manifest_parser_as_the_runtime() {
        let temp = tempfile::tempdir().unwrap();
        let mut c = Config::default();
        c.paths.game_dir = temp.path().join("game");
        c.paths.data_dir = temp.path().join("data");
        fs::create_dir_all(&c.paths.game_dir).unwrap();
        for (manifest, id) in [
            ("<Game><TitleId>1234aBcD</TitleId></Game>", "1234ABCD"),
            (
                "<Game><!-- <TitleId>BAD</TitleId> --><TitleId>7952987A</TitleId></Game>",
                "7952987A",
            ),
            ("<Game><TitleId>invalid</TitleId></Game>", "00000000"),
            ("", "00000000"),
        ] {
            fs::write(c.paths.game_dir.join("MicrosoftGame.config"), manifest).unwrap();
            assert_eq!(
                settings_path(&c).unwrap(),
                c.paths.data_dir.join(id).join("settings.ini")
            );
        }
        assert!(!c.paths.data_dir.exists());
    }
    #[test]
    fn every_explicit_launch_selection_survives_the_boundary() {
        let mut c = Config::default();
        c.launch.display_mode = "windowed".into();
        c.launch.perf_overlay = "0".into();
        c.launch.fg_backend = "ngx".into();
        c.launch.dlss_preset = "J".into();
        c.launch.skip_intro = true;
        c.launch.hide_pipeline_banner = true;
        c.launch.game_language = "es-MX".into();
        c.launch.kept_mips_mb = Some(0);
        c.launch.dred = true;
        c.launch.no_mods = true;
        c.launch.stream_budget = Some(2000);
        c.launch.card_budget = Some(6144);
        c.launch.console = "series-s".into();
        c.launch.title_args = vec!["Córdoba & two words".into(), "--execute".into()];
        let p = plan(&c, Path::new("."), Kind::Play).unwrap();
        for (key, value) in [
            ("LARP_DISPLAY_MODE", "windowed"),
            ("LARP_PERF_OVERLAY", "0"),
            ("LARP_DLSS_PRESET", "J"),
            ("LARP_SKIP_INTRO", "1"),
            ("LARP_HIDE_PIPELINE_BANNER", "1"),
            ("LARP_GAME_LANGUAGE", "es-MX"),
            ("LARP_KEPT_MIPS_MB", "0"),
            ("LARP_D3D12_DRED", "1"),
            ("LARP_NO_MODS", "1"),
        ] {
            assert_eq!(p.environment[key], value);
        }
        assert!(p.notices.iter().any(|n| n.key == "fgBackend" && n.blocking));
        assert!(!p.environment.contains_key("LARP_FG_BACKEND"));
        let args: Vec<_> = p.arguments.iter().map(|s| s.to_string_lossy()).collect();
        assert_eq!(
            &args[3..],
            [
                "--console",
                "series-s",
                "--stream-budget",
                "2000",
                "--card-budget",
                "6144",
                "--",
                "Córdoba & two words",
                "--execute"
            ]
        );
    }

    #[test]
    fn legacy_wrapper_profiles_map_to_the_launcher_runtime_contract() {
        let mut c = Config::default();
        c.launch.profile = "series-s-kbm".into();
        c.launch.console = "series-x".into();
        let p = plan(&c, Path::new("."), Kind::Play).unwrap();
        let args: Vec<_> = p.arguments.iter().map(|s| s.to_string_lossy()).collect();
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--console", "series-s"])
        );
        assert_eq!(p.environment["LARP_MNK"], "1");
        for obsolete in [
            "LARP_CONTROLS",
            "LARP_MOUSE_CAMERA",
            "LARP_KEYBOARD_DRIVING",
            "LARP_PROMPTS",
        ] {
            assert!(!p.environment.contains_key(obsolete));
        }

        c.launch.profile = "series-x-playstation".into();
        let p = plan(&c, Path::new("."), Kind::Play).unwrap();
        assert_eq!(p.environment["LARP_MNK"], "0");
        assert!(!p.environment.contains_key("LARP_DS_TRIGGERS"));
    }
    #[test]
    fn inherited_options_are_mapped_or_explicitly_blocked() {
        let mut c = Config {
            compatibility: BTreeMap::from([
                ("rt".into(), "off".into()),
                ("subrenderWorkers".into(), "16".into()),
                ("dlssInt8".into(), "m-int8".into()),
            ]),
            ..Default::default()
        };
        let p = plan(&c, Path::new("."), Kind::Play).unwrap();
        assert!(p.ensure_supported().is_err());
        assert_eq!(p.notices.iter().filter(|n| n.blocking).count(), 2);
        assert_eq!(p.environment["LARP_RT"], "off");
        assert!(!p.environment.contains_key("LARP_DLSS_INT8"));
        assert!(!p.environment.contains_key("LARP_SUBRENDER_WORKERS"));
        c.compatibility = BTreeMap::from([
            ("subrenderWorkers".into(), "6".into()),
            ("dstorageCacheGb".into(), "0".into()),
            ("useMfgUnlocker".into(), "0".into()),
        ]);
        let p = plan(&c, Path::new("."), Kind::Play).unwrap();
        p.ensure_supported().unwrap();
        assert_eq!(p.environment["LARP_SUBRENDER_WORKERS"], "6");
        assert_eq!(p.environment["LARP_DSTORAGE_CACHE_GB"], "0");
        assert!(!p.environment.contains_key("LARP_MFG_UNLOCKER"));
    }

    #[test]
    fn legacy_resolution_is_explicitly_reported_to_the_f10_runtime() {
        let temp = tempfile::tempdir().unwrap();
        let mut c = Config {
            compatibility: BTreeMap::from([("resolution".into(), "1920x1080".into())]),
            ..Default::default()
        };
        c.paths.game_dir = temp.path().join("game");
        c.paths.data_dir = temp.path().join("data");
        fs::create_dir_all(&c.paths.game_dir).unwrap();
        let p = plan(&c, Path::new("."), Kind::Play).unwrap();
        assert_eq!(p.environment["ARGENLARP_LEGACY_RESOLUTION"], "1");
        assert!(p.notices.iter().any(|n| n.key == "resolution"));
    }
    #[test]
    fn vodka_only_ini_values_are_reported_without_changing_the_file() {
        let t = tempfile::tempdir().unwrap();
        let c = Config {
            paths: crate::config::Paths {
                data_dir: t.path().to_owned(),
                ..Default::default()
            },
            ..Default::default()
        };
        let file = settings_path(&c).unwrap();
        let text = "[picture]\nresolution=1280x720\nvignette=off\nray_reconstruction=on\n";
        settings::atomic_write(&file, text.as_bytes()).unwrap();
        let p = plan(&c, Path::new("."), Kind::Play).unwrap();
        assert!(!p.notices.iter().any(|n| n.blocking));
        assert_eq!(settings::load(&file).unwrap()["vignette"], "off");
        assert_eq!(settings::load(&file).unwrap()["ray_reconstruction"], "on");
        assert_eq!(p.environment["LARP_RESOLUTION"], "1280x720");
        assert_eq!(fs::read_to_string(file).unwrap(), text);
    }
}
