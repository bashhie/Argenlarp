//! VODKA launcher process runner adapted for Argenlarp, GPL-3.0-or-later.
//! Retains separate argv/env construction, stdout/stderr readers, event batches,
//! asynchronous monitoring and explicit operation ownership. Modified 2026-12-09.
use crate::{
    compatibility,
    config::{self, Config},
    settings::{self, Values},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Play,
    Shaders,
    Inspect,
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Play => "Game",
            Self::Shaders => "Shader validation",
            Self::Inspect => "Runtime inspection",
        }
    }
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub phase: &'static str,
    pub kind: Option<Kind>,
    pub active: bool,
    pub message: String,
    pub done: Option<u64>,
    pub total: Option<u64>,
    pub failed: bool,
    pub pid: Option<u32>,
    pub exit_code: Option<i64>,
    pub image_path: Option<PathBuf>,
    pub parent_pid: Option<u32>,
    pub started_unix_ms: Option<u128>,
    pub milestones_ms: std::collections::BTreeMap<String, u128>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub source: &'static str,
    pub text: String,
}
#[derive(Default)]
struct Active {
    child: Option<Child>,
    status: Status,
    stop_at: Option<Instant>,
}
#[derive(Clone, Default)]
pub struct Runner {
    active: Arc<Mutex<Active>>,
}
pub fn command(path: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}
pub fn runtime_dir(exe: &Path) -> Result<PathBuf> {
    config::validate_path("larpExe", exe)?;
    let root = exe.parent().context("Runtime has no folder")?;
    ensure!(
        !root
            .canonicalize()?
            .ancestors()
            .any(|p| p.join(config::GAME_EXE).is_file()),
        "Keep runtime/argenlarp.exe outside original game installations"
    );
    Ok(root.to_owned())
}

/// Side-effect-free command construction: paths and user arguments never pass
/// through cmd.exe, PowerShell or a shell string.
pub fn prepare_command(config: &Config, root: &Path, kind: Kind) -> Result<Command> {
    prepare_command_with_capture(config, root, kind, None)
}

fn prepare_command_with_capture(config: &Config, root: &Path, kind: Kind, capture: Option<&Path>) -> Result<Command> {
    let mut plan = compatibility::plan(config, root, kind)?;
    if let Some(path) = capture {
        ensure!(kind == Kind::Play && config.launch.collect_telemetry && path.is_absolute(), "Invalid capture request");
        let at = plan.arguments.iter().position(|arg| arg == "--").unwrap_or(plan.arguments.len());
        plan.arguments.splice(at..at, ["--performance-output".into(), path.as_os_str().to_owned()]);
    }
    let executable = if config.paths.larp_exe.is_file() {
        crate::vodka::resolve(&config.paths.larp_exe)?
    } else {
        config.paths.larp_exe.clone()
    };
    let mut c = command(executable);
    c.current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Uncontrolled inherited overrides would contradict the displayed settings.
    // Paths/defaults are loaded into Config once; only documented controls are forwarded.
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("LARP_")
            || key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("ARGENLARP_")
        {
            c.env_remove(key);
        }
    }
    c.args(plan.arguments).envs(plan.environment);
    Ok(c)
}

/// Resolve launch-only values after committing this launch's edits. In
/// particular LARP_RESOLUTION must not be captured from the previous sidecar.
fn prepare_changed_command(config: &Config, root: &Path, kind: Kind, capture: Option<&Path>, changes: &Values) -> Result<Command> {
    if kind == Kind::Play && !changes.is_empty() {
        let path = compatibility::settings_path(config)?;
        let _lock = settings::write_lock(&path)?;
        settings::save(&path, changes)?;
    }
    compatibility::plan(config, root, kind)?.ensure_supported()?;
    prepare_command_with_capture(config, root, kind, capture)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub executable: String,
    pub arguments: Vec<String>,
    pub working_directory: String,
    pub environment: Vec<(String, String)>,
    pub settings_path: PathBuf,
    pub notices: Vec<compatibility::Notice>,
}
pub fn preview(config: &Config, kind: Kind) -> Result<Preview> {
    if kind == Kind::Play {
        config.validate_launch_paths()?;
    } else {
        config.validate()?;
        config.validate_data_paths()?;
    }
    let root = runtime_dir(&config.paths.larp_exe)?;
    crate::vodka::verify(&config.paths.larp_exe, kind != Kind::Inspect)?;
    let c = prepare_command(config, &root, kind)?;
    let plan = compatibility::plan(config, &root, kind)?;
    Ok(Preview {
        executable: c.get_program().to_string_lossy().into(),
        arguments: c.get_args().map(|a| a.to_string_lossy().into()).collect(),
        working_directory: root.display().to_string(),
        settings_path: plan.settings_path,
        notices: plan.notices,
        environment: c
            .get_envs()
            .filter_map(|(k, v)| {
                v.map(|v| (k.to_string_lossy().into(), v.to_string_lossy().into()))
            })
            .collect(),
    })
}

/// Preflight errors that can be classified before a child is created. This is
/// a metadata/version check only; adapter readiness is reported by the runtime.
pub fn preflight_failure(config: &Config, kind: Kind) -> Option<(&'static str, &'static str)> {
    let exe = &config.paths.larp_exe;
    if !exe.is_file() {
        return Some((
            "RUNTIME_NOT_FOUND",
            "ArgenLARP runtime was not found. Select the installation containing runtime/argenlarp.exe.",
        ));
    }
    if !config::profile_names().contains(&config.launch.profile.as_str()) {
        return Some((
            "PROFILE_FAILED",
            "The selected ArgenLARP profile is invalid. Choose a supported profile and save settings.",
        ));
    }
    if config.validate().is_err() {
        return Some((
            "CONFIGURATION_INVALID",
            "ArgenLARP configuration is invalid. Review Game & Paths, Profiles and Controls.",
        ));
    }
    if config::validate_path("larpExe", exe).is_err() {
        return Some((
            "RUNTIME_INVALID",
            "The selected runtime is not a valid Windows x64 argenlarp.exe. Select an intact ArgenLARP installation.",
        ));
    }
    if config.validate_data_paths().is_err() {
        return Some((
            "CONFIGURATION_INVALID",
            "Runtime data or cache paths are invalid. Choose separate writable folders outside the game and source tree.",
        ));
    }
    if crate::vodka::verify(exe, kind != Kind::Inspect).is_err() {
        return Some((
            "RUNTIME_IDENTITY_FAILED",
            "VODKA provenance, hash or required runtime files do not match. Review runtime identity in Diagnostics.",
        ));
    }
    if kind == Kind::Play && config.validate_launch_paths().is_err() {
        return Some((
            "CONFIGURATION_INVALID",
            "The game or writable data paths are invalid. Review Game & Paths and validate the installation.",
        ));
    }
    if kind == Kind::Play && crate::runtime_install::validate_selected(config).is_err() {
        return Some((
            "DEPENDENCY_UNAVAILABLE",
            "A dependency selected by the VODKA configuration is missing or differs from the pinned publisher version. Review Runtimes and Diagnostics.",
        ));
    }
    if !matches!(kind, Kind::Inspect)
        && crate::runtimes::for_config(config)
            .iter()
            .any(|component| component.required && !component.present)
    {
        return Some((
            "DEPENDENCY_UNAVAILABLE",
            "A required ArgenLARP runtime component is missing. Open Runtimes and review Diagnostics.",
        ));
    }
    if crate::diagnostics::runtime_version(config).is_err() {
        return Some((
            "RUNTIME_UNAVAILABLE",
            "argenlarp.exe could not start or report the pinned CLI version. Check Diagnostics.",
        ));
    }
    if compatibility::plan(config, exe.parent().unwrap_or(Path::new(".")), kind)
        .and_then(|plan| plan.ensure_supported())
        .is_err()
    {
        return Some((
            "UNSUPPORTED_STARTUP_OPTION",
            "A selected startup option has no supported runtime implementation. Open the launch preview and resolve its blocking notices.",
        ));
    }
    None
}

fn startup_timed_out(kind: Kind, presentation_seen: bool, elapsed: Duration) -> bool {
    kind == Kind::Play && !presentation_seen && elapsed >= Duration::from_secs(180)
}

fn failed_exit(kind: Kind, success: bool, stopped: bool) -> bool {
    !success && (kind == Kind::Play || !stopped)
}
fn progress(text: &str) -> Option<(u64, u64)> {
    let t = text.trim();
    let pair = if let Some(v) = t.strip_prefix("PROGRESS ") {
        v.split_whitespace().next()?.split_once('/')?
    } else {
        t.strip_prefix("programs ")?
            .trim()
            .split_once(" translated of ")?
    };
    let done = pair.0.parse::<u64>().ok()?;
    let total = pair.1.split_whitespace().next()?.parse::<u64>().ok()?;
    (total > 0).then_some((done.min(total), total))
}

/// Source-backed VODKA log observations, not ArgenLARP's old runtime protocol.
fn runtime_phase(current: &str, text: &str) -> Option<&'static str> {
    let (next, _) = crate::vodka::milestone(text)?;
    (next != current).then_some(next)
}

#[cfg(windows)]
fn process_image(child: &Child) -> Result<PathBuf> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        System::Threading::{PROCESS_NAME_WIN32, QueryFullProcessImageNameW},
    };
    let mut buffer = vec![0u16; 32768];
    let mut size = buffer.len() as u32;
    // Read the actual OS-owned child handle, not its requested command string.
    unsafe {
        QueryFullProcessImageNameW(
            HANDLE(child.as_raw_handle()),
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut size,
        )?;
    }
    Ok(PathBuf::from(String::from_utf16(&buffer[..size as usize])?).canonicalize()?)
}
#[cfg(not(windows))]
fn process_image(_: &Child) -> Result<PathBuf> {
    anyhow::bail!("VODKA requires Windows x64")
}
fn read_lines(stream: impl Read, source: &'static str, send: mpsc::SyncSender<Line>) {
    let mut reader = BufReader::new(stream);
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match reader.by_ref().take(65536).read_until(b'\n', &mut bytes) {
            Ok(0) => break,
            Ok(_) => {
                let text = String::from_utf8_lossy(&bytes)
                    .trim_end_matches(['\r', '\n'])
                    .to_owned();
                if send.send(Line { source, text }).is_err() {
                    break;
                }
            }
            Err(e) => {
                let _ = send.send(Line {
                    source,
                    text: format!("Reading process output: {e}"),
                });
                break;
            }
        }
    }
}
pub fn append_log(file: &mut File, base: &Path, lines: &[Line]) -> Result<()> {
    if file.metadata().is_ok_and(|m| m.len() > 8 * 1024 * 1024) {
        crate::process_log::rotate(file, base)?;
    }
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    file.seek(SeekFrom::End(0))?;
    for line in lines {
        writeln!(
            file,
            "{}",
            serde_json::json!({"timestamp":at,"source":line.source,"text":redact(&line.text)})
        )?;
    }
    file.flush()?;
    Ok(())
}
pub fn redact(text: &str) -> String {
    // Runtime output may include mod URLs or paths. Avoid recording common credential assignments.
    let lower = text.to_ascii_lowercase();
    if [
        "authorization",
        "password",
        "access_token",
        "api_key",
        "bearer ",
        "token=",
    ]
    .iter()
    .any(|k| lower.contains(k))
    {
        "[sensitive output redacted]".into()
    } else {
        text.replace('\u{1b}', "")
    }
}
impl Runner {
    pub fn record_start_failure(&self, phase: &'static str, message: &'static str, kind: Kind) {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if active.child.is_none() {
            active.status = Status {
                phase,
                kind: Some(kind),
                failed: true,
                message: message.into(),
                ..Default::default()
            };
        }
    }

    pub fn status(&self) -> Status {
        let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let mut status = active.status.clone();
        if status.phase.is_empty() {
            status.phase = "READY";
        }
        // An exited child can still be draining output and own the runtime
        // lease. Do not advertise it as ready for another launch yet.
        status.active = active.child.is_some();
        status
    }
    pub fn busy(&self) -> bool {
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .child
            .is_some()
    }
    pub fn stop(&self) -> Result<()> {
        let mut a = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = a.child.as_mut()
            && child.try_wait()?.is_none()
        {
            close_windows(child.id());
            a.stop_at = Some(Instant::now());
            a.status.message = "Stopping the running operation…".into();
        }
        Ok(())
    }
    pub fn start(
        &self,
        app: AppHandle,
        base: &Path,
        config: Config,
        kind: Kind,
        changes: Values,
    ) -> Result<()> {
        if kind == Kind::Play {
            config.validate_launch_paths()?;
        } else {
            config.validate()?;
            config.validate_data_paths()?;
            if kind == Kind::Shaders {
                config::validate_path("gameDir", &config.paths.game_dir)?;
            }
        }
        let root = runtime_dir(&config.paths.larp_exe)?;
        let lease = crate::runtime_transaction::lock(&root)?;
        crate::runtime_transaction::recover(&root)?;
        let identity = crate::vodka::verify(&config.paths.larp_exe, kind != Kind::Inspect)?;
        crate::diagnostics::runtime_version(&config)?;
        compatibility::plan(&config, &root, kind)?.ensure_supported()?;
        let capture = if kind == Kind::Play && config.launch.collect_telemetry {
            let folder = base.join("profiles");
            fs::create_dir_all(&folder)?;
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos();
            Some(folder.join(format!("runtime-{stamp}")))
        } else { None };
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        ensure!(
            active.child.is_none(),
            "An Argenlarp operation is already running"
        );
        // Never write settings while the owned game can write them. Construct
        // argv/env only after the edits, avoiding a one-launch resolution lag.
        let mut cmd = prepare_changed_command(&config, &root, kind, capture.as_deref(), &changes)?;
        if kind == Kind::Play {
            crate::runtime_install::validate_selected(&config)?;
        }
        let requested = cmd.get_envs().find(|(k, _)| *k == "LARP_RESOLUTION")
            .and_then(|(_, v)| v).map(|v| v.to_string_lossy().into_owned());
        if kind == Kind::Play && let Some(size) = &requested {
            crate::resolution_transaction::validate_display(size)?;
        }
        let mut output_transaction = if kind == Kind::Play {
            crate::resolution_transaction::Transaction::begin(&compatibility::settings_path(&config)?, requested)?
        } else { None };
        let mut log = if config.preferences.disk_logging {
            fs::create_dir_all(base.join("logs"))?;
            Some(
                OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(false)
                    .open(base.join("logs/launcher.log"))?,
            )
        } else {
            None
        };
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(error) => {
                if let Some(t) = output_transaction.as_mut() { t.failed_startup()?; }
                active.status = Status {
                    phase: "PROCESS_CREATION_FAILED",
                    kind: Some(kind),
                    failed: true,
                    message: "Windows could not create the runtime process. Check executable access and Diagnostics.".into(),
                    ..Default::default()
                };
                let _ = app.emit("process-status", &active.status);
                return Err(error)
                    .context("Starting the VODKA-derived ArgenLARP F10 runtime (argenlarp.exe)");
            }
        };
        let pid = child.id();
        let image = match process_image(&child) {
            Ok(image) if image == identity.executable => image,
            result => {
                // Fail closed before accepting an unknown process as this run.
                let _ = child.kill();
                let _ = child.wait();
                anyhow::bail!("Could not verify the actual VODKA child image: {result:?}");
            }
        };
        let started = Instant::now();
        let started_unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let history_id = match crate::history::start(base, &config, kind, pid) {
            Ok(id) => Some(id),
            Err(error) => {
                let _ = app.emit(
                    "process-log",
                    &[Line {
                        source: "launcher",
                        text: format!("Could not record launch history: {error:#}"),
                    }],
                );
                None
            }
        };
        if let Some(file) = log.as_mut() {
            let _ = append_log(
                file,
                base,
                &[Line {
                    source: "launcher",
                    text: serde_json::json!({"event":"argenlarp-process-created", "pid":pid, "parentPid":std::process::id(), "imagePath":image, "runtimeSha256":identity.manifest.runtime_sha256, "runtimeCommit":identity.manifest.runtime_commit, "integrationPatchSha256":identity.manifest.integration_patch_sha256, "startedUnixMs":started_unix_ms, "arguments":cmd.get_args().map(|a| a.to_string_lossy()).collect::<Vec<_>>(), "environment":cmd.get_envs().filter_map(|(k,v)|v.map(|v|(k.to_string_lossy(),v.to_string_lossy()))).collect::<Vec<_>>()}).to_string(),
                }],
            );
        }
        let stdout = child.stdout.take().context("Missing stdout pipe")?;
        let stderr = child.stderr.take().context("Missing stderr pipe")?;
        active.child = Some(child);
        active.stop_at = None;
        active.status = Status {
            phase: "PROCESS_CREATED",
            kind: Some(kind),
            active: true,
            message: format!("{} process started", kind.label()),
            pid: Some(pid),
            image_path: Some(image),
            parent_pid: Some(std::process::id()),
            started_unix_ms: Some(started_unix_ms),
            ..Default::default()
        };
        let _ = app.emit("process-status", &active.status);
        drop(active);
        let runner = self.clone();
        let base = base.to_owned();
        thread::spawn(move || {
            let mut minimized_by_runner = false;
            let (send, recv) = mpsc::sync_channel(512);
            let errors = send.clone();
            thread::spawn(move || read_lines(stdout, "stdout", send));
            thread::spawn(move || read_lines(stderr, "stderr", errors));
            let mut disconnected = false;
            let mut exited_at = None;
            let mut runtime_stage = "PROCESS_CREATED";
            let mut stage_at = Instant::now();
            let mut presentation_seen = false;
            let mut timeout_reported = false;
            loop {
                let mut lines = Vec::new();
                match recv.recv_timeout(Duration::from_millis(75)) {
                    Ok(l) => lines.push(l),
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        disconnected = true;
                        thread::sleep(Duration::from_millis(75));
                    }
                    Err(_) => {}
                }
                lines.extend(recv.try_iter().take(127));
                for line in &mut lines {
                    line.text = redact(&line.text);
                }
                if !lines.is_empty() {
                    if let Some(file) = log.as_mut()
                        && let Err(error) = append_log(file, &base, &lines)
                    {
                        lines.push(Line {
                            source: "launcher",
                            text: format!("Disk logging stopped: {error:#}"),
                        });
                        log = None;
                    }
                    let _ = app.emit("process-log", &lines);
                }
                let mut a = runner.active.lock().unwrap_or_else(|e| e.into_inner());
                for l in &lines {
                    if let Some(t) = output_transaction.as_mut() {
                        match t.observe(&l.text) {
                            Ok(true) => { a.status.milestones_ms.entry("OUTPUT_PRESENTED".into()).or_insert(started.elapsed().as_millis()); }
                            Err(e) => { a.status.message = format!("Output confirmation failed: {e:#}"); }
                            _ => {}
                        }
                    }
                    if kind == Kind::Play
                        && let Some(phase) = runtime_phase(runtime_stage, &l.text)
                    {
                            runtime_stage = phase;
                            stage_at = Instant::now();
                            timeout_reported = false;
                            presentation_seen |= phase == "PRESENTATION_INITIALIZED";
                            if phase == "PRESENTATION_INITIALIZED"
                                && config.launch.auto_minimize && !minimized_by_runner
                                && let Some(window) = app.get_webview_window("main")
                                && !window.is_minimized().unwrap_or(true)
                            {
                                minimized_by_runner = window.minimize().is_ok();
                            }
                            a.status
                                .milestones_ms
                                .entry(phase.into())
                                .or_insert(started.elapsed().as_millis());
                            a.status.phase = phase;
                            if let Some((_, message)) = crate::vodka::milestone(&l.text) {
                                a.status.message = message.into();
                            }
                            let _ = app.emit("process-status", &a.status);
                    }
                    if kind == Kind::Shaders
                        && let Some((d, t)) = progress(&l.text)
                    {
                        a.status.done = Some(d);
                        a.status.total = Some(t);
                        a.status.message = format!("Validated {d} / {t} shaders");
                        let _ = app.emit("process-status", &a.status);
                    }
                }
                if a.status.active {
                    if !timeout_reported
                        && !a.status.failed
                        && a.stop_at.is_none()
                        && startup_timed_out(kind, presentation_seen, stage_at.elapsed())
                    {
                        // Keep ownership and output readers alive. Cold compilation
                        // can legitimately be slow; killing a title may lose saves.
                        // A late versioned stage can recover without a second launch.
                        timeout_reported = true;
                        a.status.phase = "STARTUP_TIMEOUT";
                        a.status.message = format!(
                            "No presentation readiness signal for 180 seconds (last stage: {runtime_stage}). Review Diagnostics; wait for compilation or use Stop. The runtime remains tracked."
                        );
                        let _ = app.emit("process-status", &a.status);
                    }
                    if kind != Kind::Play
                        && a.stop_at
                            .is_some_and(|at| at.elapsed() > Duration::from_secs(3))
                        && let Some(c) = a.child.as_mut()
                    {
                        let _ = c.kill();
                    }
                    let waited = a.child.as_mut().expect("active child").try_wait();
                    match waited {
                        Ok(Some(exit)) => {
                            let stopped = a.stop_at.is_some();
                            a.status.active = false;
                            a.status.failed |= failed_exit(kind, exit.success(), stopped);
                            a.status.phase = if a.status.failed { "FAILED" } else { "STOPPED" };
                            a.status.exit_code = exit.code().map(|c| c as i64);
                            a.status.message = if stopped && !exit.success() && kind == Kind::Play {
                                format!(
                                    "Runtime failed during shutdown: {exit}. Review Diagnostics."
                                )
                            } else if stopped {
                                "Operation stopped".into()
                            } else if exit.success() {
                                format!("{} finished", kind.label())
                            } else {
                                format!("{} exited: {exit}", kind.label())
                            };
                            exited_at = Some(Instant::now());
                        }
                        Err(e) => {
                            a.status.active = false;
                            a.status.failed = true;
                            a.status.phase = "FAILED";
                            a.status.message = format!("Monitoring process: {e}");
                            exited_at = Some(Instant::now());
                        }
                        _ => {}
                    }
                }
                if !a.status.active
                    && (disconnected
                        || exited_at.is_some_and(|at| at.elapsed() > Duration::from_secs(1)))
                {
                    if let Some(t) = output_transaction.as_mut() {
                        match t.failed_startup() {
                            Ok(true) => { a.status.message.push_str("; unconfirmed output restored to last presented size (or title default)"); }
                            Err(e) => { a.status.message.push_str(&format!("; output rollback failed: {e:#}")); }
                            _ => {}
                        }
                    }
                    let completion = Line {
                        source: "launcher",
                        text: format!("{}; exit_code={:?}", a.status.message, a.status.exit_code),
                    };
                    if let Some(file) = log.as_mut() {
                        let _ = append_log(file, &base, std::slice::from_ref(&completion));
                    }
                    if let Some(id) = &history_id
                        && let Err(error) =
                            crate::history::finish(&base, id, a.status.exit_code, a.status.failed)
                    {
                        let _ = app.emit(
                            "process-log",
                            &[Line {
                                source: "launcher",
                                text: format!("Could not save launch history: {error:#}"),
                            }],
                        );
                    }
                    // Publish readiness only after output and the journal are
                    // settled, while still owning the runtime lease.
                    a.child = None;
                    a.stop_at = None;
                    if minimized_by_runner && let Some(window) = app.get_webview_window("main") {
                        let _ = window.unminimize();
                    }
                    drop(lease);
                    let _ = app.emit("process-log", &[completion]);
                    let _ = app.emit("process-status", &a.status);
                    break;
                }
            }
        });
        Ok(())
    }
}
#[cfg(windows)]
fn close_windows(pid: u32) {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
    };
    use windows::core::BOOL;
    unsafe extern "system" fn each(window: HWND, data: LPARAM) -> BOOL {
        let mut owner = 0;
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut owner));
            if owner == data.0 as u32 {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        BOOL(1)
    }
    // SAFETY: callback reads a process id carried by value; no borrowed pointer.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(pid as isize));
    }
}
#[cfg(not(windows))]
fn close_windows(_: u32) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn this_launch_uses_the_new_resolution_and_rejects_invalid_edits() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Config::default();
        c.paths.data_dir = dir.path().to_owned();
        c.paths.larp_exe = "C:/Runtime/argenlarp.exe".into();
        let root = Path::new("C:/Runtime");
        let file = compatibility::settings_path(&c).unwrap();
        settings::save(&file, &Values::from([("resolution".into(), "1920x1080".into())])).unwrap();
        let changes = Values::from([("resolution".into(), "1280x720".into())]);
        let cmd = prepare_changed_command(&c, root, Kind::Play, None, &changes).unwrap();
        assert_eq!(cmd.get_envs().find(|(k, _)| *k == "LARP_RESOLUTION").unwrap().1.unwrap(), "1280x720");
        let bad = Values::from([("resolution".into(), "17x0".into())]);
        assert!(prepare_changed_command(&c, root, Kind::Play, None, &bad).is_err());
        assert_eq!(settings::load(&file).unwrap()["resolution"], "1280x720");
    }
    #[test]
    fn capture_arguments_precede_title_arguments_and_recording_modes_reach_the_runtime() {
        let mut c = Config::default();
        c.paths.larp_exe = "C:/Runtime/argenlarp.exe".into();
        c.launch.title_args = vec!["two words".into()];
        c.launch.collect_telemetry = true;
        let output = Path::new("C:/Evidence/session with spaces");
        for (mode, expected) in [("default", None), ("immediate", Some("0")), ("deferred", Some("1"))] {
            c.launch.recording_mode = mode.into();
            let plan = compatibility::plan(&c, Path::new("C:/Runtime"), Kind::Play).unwrap();
            plan.ensure_supported().unwrap();
            assert_eq!(plan.environment.get("LARP_DEFER_LISTS").and_then(|v| v.to_str()), expected);
            let command = prepare_command_with_capture(&c, Path::new("C:/Runtime"), Kind::Play, Some(output)).unwrap();
            let args: Vec<_> = command.get_args().map(|a| a.to_string_lossy()).collect();
            let capture = args.iter().position(|a| a == "--performance-output").unwrap();
            let title = args.iter().position(|a| a == "--").unwrap();
            assert_eq!(args[capture+1], output.to_string_lossy());
            assert!(capture < title);
            assert_eq!(args[title+1], "two words");
        }
    }
    #[test]
    fn argv_and_env_are_separate_and_unsupported_vodka_flags_are_absent() {
        let mut c = Config::default();
        c.paths.larp_exe = "C:/Runtime/argenlarp.exe".into();
        c.paths.game_dir = "C:/A game & $folder".into();
        c.launch.title_args = vec!["two words".into(), "; no shell".into()];
        c.launch.console = "series-s".into();
        let cmd = prepare_command(&c, Path::new("C:/Runtime"), Kind::Play).unwrap();
        let args: Vec<_> = cmd
            .get_args()
            .map(|s| s.to_string_lossy().to_string())
            .collect();
        assert_eq!(Path::new(&args[1]), c.game_executable());
        assert_eq!(&args[5..], ["--", "two words", "; no shell"]);
        assert!(!cmd.get_envs().any(|(k, _)| {
            [
                "LARP_OWNED",
                "LARP_RT",
                "LARP_LAZY_PIPELINES",
                "LARP_CONTROLS_INI",
            ]
            .iter()
            .any(|n| k == std::ffi::OsStr::new(n))
        }));
    }
    #[test]
    fn shader_validation_uses_the_supported_cli() {
        let cmd = prepare_command(&Config::default(), Path::new("."), Kind::Shaders).unwrap();
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args[0], "prepare-shaders");
        assert!(args.contains(&std::ffi::OsStr::new("--prepare-mode")));
        assert!(args.contains(&std::ffi::OsStr::new("balanced")));
    }
    #[test]
    fn progress_matches_compatible_runtime_output() {
        assert_eq!(progress("PROGRESS 4/12"), Some((4, 12)));
        assert_eq!(
            progress("programs 59 translated of 60 shaders"),
            Some((59, 60))
        );
        assert_eq!(progress("PROGRESS 0/0"), None);
    }
    #[test]
    fn runtime_milestones_distinguish_engine_start_from_gameplay() {
        assert_eq!(
            runtime_phase(
                "PROCESS_CREATED",
                "mapped at      0x140000000 (preferred 0x140000000)"
            ),
            Some("ENGINE_INITIALIZED")
        );
        assert_eq!(
            runtime_phase("ENGINE_INITIALIZED", "host device: D3D12 device made"),
            Some("ADAPTER_INITIALIZED")
        );
        assert_eq!(
            runtime_phase("ADAPTER_INITIALIZED", "swap chain: presenting to a window"),
            Some("PRESENTATION_INITIALIZED")
        );
        assert_eq!(
            runtime_phase("RUNTIME_INITIALIZED", "ARGENLARP_STATUS 1 GAME_INITIALIZED"),
            None
        );
        assert_eq!(
            runtime_phase("ENGINE_INITIALIZED", "ARGENLARP_STATUS 1 ADAPTER_FAILED"),
            None
        );
        assert_eq!(
            runtime_phase("PROCESS_CREATED", "ArgenLARP runtime ready"),
            None
        );
        assert_eq!(runtime_phase("PROCESS_CREATED", "process started"), None);
    }

    #[test]
    fn preflight_distinguishes_missing_runtime_and_invalid_profile() {
        let config = Config::default();
        assert_eq!(
            preflight_failure(&config, Kind::Play).map(|failure| failure.0),
            Some("RUNTIME_NOT_FOUND")
        );
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("argenlarp.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let mut config = Config::default();
        config.paths.larp_exe = exe;
        config.launch.profile = "unsupported-profile".into();
        assert_eq!(
            preflight_failure(&config, Kind::Play).map(|failure| failure.0),
            Some("PROFILE_FAILED")
        );
    }
    #[test]
    fn preflight_rejects_invalid_pe_before_attempting_process_creation() {
        let temp = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.paths.larp_exe = temp.path().join("argenlarp.exe");
        fs::write(&config.paths.larp_exe, b"not a Windows executable").unwrap();
        assert_eq!(
            preflight_failure(&config, Kind::Inspect).map(|failure| failure.0),
            Some("RUNTIME_INVALID")
        );
    }
    #[test]
    fn startup_deadline_never_claims_readiness_or_times_out_an_initialized_presenter() {
        assert!(!startup_timed_out(
            Kind::Play,
            false,
            Duration::from_secs(179)
        ));
        assert!(startup_timed_out(
            Kind::Play,
            false,
            Duration::from_secs(180)
        ));
        assert!(!startup_timed_out(
            Kind::Play,
            true,
            Duration::from_secs(600)
        ));
        assert!(!startup_timed_out(
            Kind::Inspect,
            false,
            Duration::from_secs(600)
        ));
        assert_eq!(
            runtime_phase("ADAPTER_INITIALIZED", "swap chain: presenting to a window"),
            Some("PRESENTATION_INITIALIZED")
        );
    }
    #[test]
    fn adapter_can_initialize_during_native_setup_before_engine_hooks_finish() {
        assert_eq!(
            runtime_phase("PROCESS_CREATED", "host device: D3D12 device made"),
            Some("ADAPTER_INITIALIZED")
        );
        assert_eq!(
            runtime_phase(
                "ADAPTER_INITIALIZED",
                "mapped at      0x140000000 (preferred 0x140000000)"
            ),
            Some("ENGINE_INITIALIZED")
        );
    }
    #[test]
    fn requested_game_stop_never_masks_a_nonzero_process_exit() {
        assert!(failed_exit(Kind::Play, false, true));
        assert!(failed_exit(Kind::Play, false, false));
        assert!(!failed_exit(Kind::Play, true, true));
        assert!(!failed_exit(Kind::Inspect, false, true));
        assert!(failed_exit(Kind::Inspect, false, false));
    }
    #[test]
    fn actual_child_reports_output_and_nonzero_exit() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("fixture.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let out = command(exe).arg("--list").output().unwrap();
        assert!(out.status.success());
        assert!(!out.stdout.is_empty());
        let out = command(std::env::current_exe().unwrap())
            .arg("--unsupported-test-harness-flag")
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(!out.stderr.is_empty());
    }

    #[test]
    fn exited_child_remains_busy_until_output_and_runtime_lease_are_released() {
        let mut child = command(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        assert!(child.wait().unwrap().success());
        let runner = Runner {
            active: Arc::new(Mutex::new(Active {
                child: Some(child),
                status: Status::default(),
                stop_at: None,
            })),
        };
        assert!(runner.busy());
        assert!(runner.status().active);
        runner.active.lock().unwrap().child = None;
        assert!(!runner.busy());
        assert!(!runner.status().active);
    }
    #[test]
    fn redacts_secrets_and_rotates_structured_logs() {
        assert_eq!(
            redact("Authorization: Bearer secret"),
            "[sensitive output redacted]"
        );
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir(temp.path().join("logs")).unwrap();
        let path = temp.path().join("logs/launcher.log");
        let mut log = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .unwrap();
        append_log(
            &mut log,
            temp.path(),
            &[Line {
                source: "stderr",
                text: "safe output".into(),
            }],
        )
        .unwrap();
        let line: serde_json::Value =
            serde_json::from_str(fs::read_to_string(&path).unwrap().trim()).unwrap();
        assert_eq!(line["source"], "stderr");
        log.set_len(8 * 1024 * 1024 + 1).unwrap();
        append_log(
            &mut log,
            temp.path(),
            &[Line {
                source: "stdout",
                text: "next".into(),
            }],
        )
        .unwrap();
        assert!(temp.path().join("logs/previous-launch.log").is_file());
        assert!(fs::metadata(path).unwrap().len() < 1024);
    }
}
