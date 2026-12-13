#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Tauri IPC/bootstrap adapted from VODKA, GPL-3.0-or-later, 2026-12-09.
mod compatibility;
mod config;
mod diagnostics;
mod disk_space;
mod hardware;
mod history;
mod mods;
mod inherited;
mod package_cache;
mod packages;
mod pcsetup;
mod process;
mod resolution_transaction;
mod process_log;
mod runtime_install;
mod runtime_transaction;
mod runtimes;
mod saves;
mod settings;
mod toolkit;
mod updater;
mod updater_signature;
mod vodka;
use anyhow::{Context, Result, ensure};
use config::Config;
use serde::Serialize;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent, async_runtime};
#[derive(Serialize)]
struct CommandError {
    code: &'static str,
    message: String,
}
impl CommandError {
    fn worker(error: impl std::fmt::Display) -> Self {
        Self {
            code: "worker_failed",
            message: error.to_string(),
        }
    }
}
type Reply<T> = std::result::Result<T, CommandError>;
#[tauri::command]
fn mod_inventory(config: Config) -> Reply<mods::Inventory> { reply(mods::inventory(&config)) }
fn reply<T>(result: Result<T>) -> Reply<T> {
    result.map_err(|e| CommandError {
        code: "operation_failed",
        message: format!("{e:#}"),
    })
}
#[derive(Clone)]
struct Launcher {
    wrapper_applied: Arc<AtomicBool>,
    base: PathBuf,
    settings_io: Arc<Mutex<()>>,
    runner: process::Runner,
    ready: Arc<AtomicBool>,
    cancel_runtime: Arc<AtomicBool>,
    runtime_operation: Arc<AtomicBool>,
    update_operation: Arc<AtomicBool>,
    cancel_update: Arc<AtomicBool>,
}
struct RuntimeOperation(Arc<AtomicBool>);
impl RuntimeOperation {
    fn begin(flag: &Arc<AtomicBool>) -> Result<Self> {
        ensure!(
            flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok(),
            "A runtime package operation is already running"
        );
        Ok(Self(Arc::clone(flag)))
    }
}
impl Drop for RuntimeOperation {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
#[tauri::command]
fn frontend_ready(state: State<'_, Launcher>) {
    state.ready.store(true, Ordering::Release);
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    wrapper_request: bool,
    app_version: String,
    config: Config,
    config_path: PathBuf,
    definitions: Vec<settings::Definition>,
    inherited_definitions: Vec<inherited::Definition>,
    default_shortcuts: settings::Values,
    notice: Option<String>,
    process: process::Status,
    legacy_configs: Vec<PathBuf>,
}
#[tauri::command]
async fn bootstrap(state: State<'_, Launcher>) -> Reply<Bootstrap> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let (mut config, notice) = match Config::load(&state.base) {
            Ok(config) => (config, None),
            Err(error) => (Config::initial(&state.base), Some(format!(
                "Could not load launcher settings: {error:#}. The original file is preserved; saving will replace launcher preferences only."
            ))),
        };
        let wrapper_request = !state.wrapper_applied.swap(true, Ordering::AcqRel)
            && std::env::var_os("ARGENLARP_PROFILE").is_some();
        if wrapper_request { config.apply_wrapper_request(); }
        Bootstrap {
            wrapper_request,
            app_version: updater::CURRENT_VERSION.into(), config,
            config_path: state.base.join(config::CONFIG_FILE),
            definitions: settings::definitions(),
            inherited_definitions: inherited::definitions(),
            default_shortcuts: config::default_shortcuts(),
            notice, process: state.runner.status(), legacy_configs: config::legacy_candidates(),
        }
    }).await.map_err(CommandError::worker)
}
#[tauri::command]
async fn import_legacy_config(path: PathBuf) -> Reply<Config> {
    async_runtime::spawn_blocking(move || reply(config::import_legacy(&path)))
        .await
        .map_err(CommandError::worker)?
}
#[tauri::command]
async fn hardware_info() -> Reply<hardware::Hardware> {
    async_runtime::spawn_blocking(hardware::detect)
        .await
        .map_err(CommandError::worker)
}
#[tauri::command]
async fn pc_setup(config: Config) -> Reply<pcsetup::Setup> {
    async_runtime::spawn_blocking(move || pcsetup::inspect(&config))
        .await
        .map_err(CommandError::worker)
}
#[tauri::command]
async fn launch_history(state: State<'_, Launcher>) -> Reply<Vec<history::Entry>> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || reply(history::list(&base)))
        .await
        .map_err(CommandError::worker)?
}
#[tauri::command]
async fn configuration_backups(state: State<'_, Launcher>) -> Reply<Vec<toolkit::BackupInfo>> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || reply(toolkit::backups(&base)))
        .await
        .map_err(CommandError::worker)?
}
#[tauri::command]
async fn backup_configuration(
    state: State<'_, Launcher>,
    config: Config,
) -> Reply<Vec<toolkit::BackupInfo>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(
                !state.runner.busy(),
                "Stop the runtime before backing up settings"
            );
            toolkit::create_backup(&state.base, &config)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn restore_configuration(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    id: String,
    revision: String,
    confirmed: bool,
) -> Reply<settings::Snapshot> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(confirmed, "Confirm configuration restoration first");
            ensure!(
                !state.runner.busy(),
                "Stop the runtime before restoring settings"
            );
            let (config, snapshot) = toolkit::restore(&state.base, &config, &id, &revision)?;
            app.emit("config-changed", config)?;
            app.emit("settings-changed", &snapshot)?;
            Ok(snapshot)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn import_graphics_profile(path: PathBuf) -> Reply<toolkit::ProfileFile> {
    async_runtime::spawn_blocking(move || reply(toolkit::import_profile(&path)))
        .await
        .map_err(CommandError::worker)?
}

#[tauri::command]
async fn list_saves(state: State<'_, Launcher>, config: Config) -> Reply<saves::Listing> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(!state.runner.busy(), "Close the game before reading saves");
            saves::ensure_no_legacy_game()?;
            saves::list(&config)
        })())
    }).await.map_err(CommandError::worker)?
}

#[tauri::command]
async fn preview_save_zip(
    state: State<'_, Launcher>,
    config: Config,
    path: PathBuf,
) -> Reply<saves::Preview> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(
                !state.runner.busy(),
                "Close the game before inspecting save data"
            );
            saves::ensure_no_legacy_game()?;
            saves::preview(&config, &path)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}

#[tauri::command]
async fn import_save_zip(
    state: State<'_, Launcher>,
    config: Config,
    path: PathBuf,
    archive_sha256: String,
    target_revision: String,
    confirmed: bool,
) -> Reply<saves::Imported> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(
                !state.runner.busy(),
                "Close the game before importing saves"
            );
            saves::ensure_no_legacy_game()?;
            saves::import(&config, &path, &archive_sha256, &target_revision, confirmed)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}

#[tauri::command]
async fn export_save_zip(
    state: State<'_, Launcher>,
    config: Config,
    path: PathBuf,
) -> Reply<PathBuf> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(
                !state.runner.busy(),
                "Close the game before exporting saves"
            );
            saves::ensure_no_legacy_game()?;
            saves::export(&config, &path)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}

#[tauri::command]
async fn recover_save_import(
    state: State<'_, Launcher>,
    config: Config,
    confirmed: bool,
) -> Reply<PathBuf> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(
                confirmed && !state.runner.busy(),
                "Confirm recovery with the game closed"
            );
            saves::ensure_no_legacy_game()?;
            saves::recover(&config)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn export_graphics_profile(
    state: State<'_, Launcher>,
    profile: toolkit::ProfileFile,
) -> Reply<PathBuf> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || reply(toolkit::export_profile(&base, profile)))
        .await
        .map_err(CommandError::worker)?
}
#[tauri::command]
async fn check_updates(preview: bool) -> Reply<Vec<updater::Release>> {
    async_runtime::spawn_blocking(move || reply(updater::check(preview)))
        .await
        .map_err(CommandError::worker)?
}
#[tauri::command]
async fn download_update(
    app: AppHandle,
    state: State<'_, Launcher>,
    asset_id: u64,
    expected: String,
) -> Reply<PathBuf> {
    let state = state.inner().clone();
    let operation = reply(RuntimeOperation::begin(&state.update_operation))?;
    state.cancel_update.store(false, Ordering::Release);
    let result = async_runtime::spawn_blocking(move || {
        reply(updater::download(
            &state.base,
            &app,
            asset_id,
            &expected,
            &state.cancel_update,
        ))
    })
    .await
    .map_err(CommandError::worker);
    drop(operation);
    result?
}
#[tauri::command]
fn cancel_update_download(state: State<'_, Launcher>) {
    state.cancel_update.store(true, Ordering::Release);
}
#[tauri::command]
async fn open_location(state: State<'_, Launcher>, config: Config, location: String) -> Reply<()> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let path = match location.as_str() {
                "game" => config.paths.game_dir,
                "runtime" => config
                    .paths
                    .larp_exe
                    .parent()
                    .context("Select a runtime first")?
                    .to_path_buf(),
                "data" => config.paths.data_dir,
                "cache" => config.paths.cache_dir,
                "config" => base.clone(),
                "logs" => base.join("logs"),
                "exports" => base.join("exports"),
                "updates" => base.join("updates"),
                _ => anyhow::bail!("Unknown quick-action location"),
            };
            ensure!(
                path.is_absolute() && path.is_dir(),
                "This directory has not been created or is unavailable: {}",
                path.display()
            );
            let explorer = std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .context("Windows folder unavailable")?
                .join("explorer.exe");
            process::command(explorer).arg(path).spawn()?;
            Ok(())
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn validate_installation(config: Config) -> Reply<config::Installation> {
    async_runtime::spawn_blocking(move || config::installation(&config))
        .await
        .map_err(CommandError::worker)
}
#[tauri::command]
async fn save_config(app: AppHandle, state: State<'_, Launcher>, config: Config) -> Reply<()> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            config.validate_data_paths()?;
            for (key, path) in [
                ("gameDir", &config.paths.game_dir),
                ("gameExe", &config.paths.game_exe),
                ("larpExe", &config.paths.larp_exe),
                ("controls", &config.paths.controls),
                ("shaderReplace", &config.paths.shader_replace),
            ] {
                if !path.as_os_str().is_empty() {
                    config::validate_path(key, path)?;
                }
            }
            config.save(&state.base)?;
            app.emit("config-changed", &config)?;
            Ok(())
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn load_settings(state: State<'_, Launcher>, config: Config) -> Reply<settings::Snapshot> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            config.validate_data_paths()?;
            settings::snapshot(&compatibility::settings_path(&config)?)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn save_settings(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    changes: settings::Values,
    revision: String,
    path: PathBuf,
) -> Reply<settings::Snapshot> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(
                !state.runner.busy(),
                "Stop the runtime before editing its settings"
            );
            saves::ensure_no_legacy_game()?;
            config.validate_data_paths()?;
            let current = compatibility::settings_path(&config)?;
            ensure!(
                path == current,
                "Selected title or manifest changed. Reload graphics before saving."
            );
            let snapshot = settings::save_checked(&current, &changes, &revision)?;
            app.emit("settings-changed", &snapshot)?;
            Ok(snapshot)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn preview_launch(config: Config, kind: process::Kind) -> Reply<process::Preview> {
    async_runtime::spawn_blocking(move || reply(process::preview(&config, kind)))
        .await
        .map_err(CommandError::worker)?
}
#[tauri::command]
async fn start_process(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    kind: process::Kind,
) -> Reply<()> {
    let state = state.inner().clone();
    let failure_app = app.clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            if let Some((phase, message)) = process::preflight_failure(&config, kind) {
                state.runner.record_start_failure(phase, message, kind);
                let _ = failure_app.emit("process-status", state.runner.status());
                anyhow::bail!(message);
            }
            if kind == process::Kind::Play {
                saves::ensure_recovered(&config)?;
            }
            state
                .runner
                .start(app, &state.base, config, kind, settings::Values::new())
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
fn process_status(state: State<'_, Launcher>) -> process::Status {
    state.runner.status()
}
#[tauri::command]
fn stop_process(state: State<'_, Launcher>) -> Reply<()> {
    reply(state.runner.stop())
}
#[tauri::command]
async fn diagnostic_info(
    state: State<'_, Launcher>,
    config: Config,
) -> Reply<diagnostics::Diagnostics> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || reply(diagnostics::inspect(&base, &config)))
        .await
        .map_err(CommandError::worker)?
}
#[tauri::command]
async fn runtime_version(config: Config) -> Reply<String> {
    async_runtime::spawn_blocking(move || reply(diagnostics::runtime_version(&config)))
        .await
        .map_err(CommandError::worker)?
}
#[tauri::command]
async fn select_vodka_runtime(path: PathBuf) -> Reply<PathBuf> {
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let exe = vodka::resolve(&path)?;
            vodka::verify(&exe, true)?;
            Ok(exe)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn runtime_packages(config: Config) -> Reply<Vec<runtime_install::Status>> {
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let root = process::runtime_dir(&config.paths.larp_exe)?;
            Ok(runtime_install::list(&root))
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn install_runtime(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    id: Option<String>,
) -> Reply<Vec<runtime_install::Status>> {
    let state = state.inner().clone();
    let operation = reply(RuntimeOperation::begin(&state.runtime_operation))?;
    state.cancel_runtime.store(false, Ordering::Release);
    let result = async_runtime::spawn_blocking(move || {
        reply((|| {
            let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
            ensure!(
                !state.runner.busy(),
                "Stop the runtime before installing libraries"
            );
            let root = runtime_install::installation_root(&config)?;
            let ids = match id {
                Some(id) => vec![id],
                None => runtime_install::selected_dependencies(&config)?
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            };
            for id in ids {
                runtime_install::install(
                    &app,
                    &root,
                    &state.base.join("packages"),
                    Some(&id),
                    &state.cancel_runtime,
                )?;
            }
            Ok(runtime_install::list(&root))
        })())
    })
    .await
    .map_err(CommandError::worker);
    drop(operation);
    result?
}
#[tauri::command]
fn cancel_runtime_install(state: State<'_, Launcher>) {
    if state.runtime_operation.load(Ordering::Acquire) {
        state.cancel_runtime.store(true, Ordering::Release);
    }
}
#[tauri::command]
async fn runtime_backups(
    state: State<'_, Launcher>,
    config: Config,
) -> Reply<Vec<runtime_transaction::Backup>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(
                !state.runtime_operation.load(Ordering::Acquire),
                "Runtime package operation is in progress"
            );
            let root = runtime_install::installation_root(&config)?;
            let _lease = runtime_transaction::lock(&root)?;
            runtime_transaction::list(&root)
        })())
    })
    .await
    .map_err(CommandError::worker)?
}
#[tauri::command]
async fn restore_runtime(state: State<'_, Launcher>, config: Config, id: String) -> Reply<()> {
    let state = state.inner().clone();
    let operation = reply(RuntimeOperation::begin(&state.runtime_operation))?;
    state.cancel_runtime.store(false, Ordering::Release);
    let result = async_runtime::spawn_blocking(move || {
        let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
        reply((|| {
            ensure!(
                !state.runner.busy(),
                "Stop the runtime before restoring libraries"
            );
            let root = runtime_install::installation_root(&config)?;
            runtime_transaction::restore(&root, &id)
        })())
    })
    .await
    .map_err(CommandError::worker);
    drop(operation);
    result?
}
#[tauri::command]
async fn import_runtime(
    state: State<'_, Launcher>,
    config: Config,
    id: String,
    files: Vec<PathBuf>,
) -> Reply<Vec<runtime_install::Status>> {
    let state = state.inner().clone();
    let operation = reply(RuntimeOperation::begin(&state.runtime_operation))?;
    state.cancel_runtime.store(false, Ordering::Release);
    let result = async_runtime::spawn_blocking(move || {
        reply((|| {
            let _guard = state.settings_io.lock().unwrap_or_else(|e| e.into_inner());
            ensure!(
                !state.runner.busy(),
                "Stop the runtime before installing libraries"
            );
            let root = runtime_install::installation_root(&config)?;
            runtime_install::import(&root, &state.base.join("packages"), &id, &files)?;
            Ok(runtime_install::list(&root))
        })())
    })
    .await
    .map_err(CommandError::worker);
    drop(operation);
    result?
}
#[tauri::command]
fn open_logs(state: State<'_, Launcher>) -> Reply<()> {
    reply((|| {
        let path = state.base.join("logs");
        fs::create_dir_all(&path)?;
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("Windows folder unavailable")?
            .join("explorer.exe");
        process::command(explorer).arg(path).spawn()?;
        Ok(())
    })())
}
#[tauri::command]
fn open_project(page: String) -> Reply<()> {
    reply((|| {
        ensure!(
            ["source", "releases", "issues"].contains(&page.as_str()),
            "Unknown project page"
        );
        let url = match page.as_str() {
            "releases" => "https://github.com/bashhie/Argenlarp/releases",
            "issues" => "https://github.com/bashhie/Argenlarp/issues",
            _ => "https://github.com/bashhie/Argenlarp",
        };
        #[cfg(windows)]
        {
            use windows::Win32::{
                UI::Shell::ShellExecuteW, UI::WindowsAndMessaging::SW_SHOWNORMAL,
            };
            use windows::core::PCWSTR;
            let wide: Vec<_> = url.encode_utf16().chain(Some(0)).collect();
            // SAFETY: the fixed HTTPS URL is NUL terminated and lives through the call.
            unsafe {
                let result = ShellExecuteW(
                    None,
                    PCWSTR::null(),
                    PCWSTR(wide.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
                ensure!((result.0 as isize) > 32, "Could not open the browser");
            }
        }
        Ok(())
    })())
}
#[tauri::command]
fn confirm_close(app: AppHandle, state: State<'_, Launcher>, stop: bool) -> Reply<()> {
    if stop {
        reply(state.runner.stop())?;
        let runner = state.runner.clone();
        std::thread::spawn(move || {
            // A stop request must retain the launcher and child ownership until
            // save-aware shutdown actually completes. Detach is a separate choice.
            while runner.busy() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            app.exit(0);
        });
    } else {
        app.exit(0);
    }
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let result = (|| -> Result<()> {
                // Launcher-only override for portable deployment and isolated validation.
                let base = std::env::var_os("ARGENLARP_LAUNCHER_HOME")
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .unwrap_or(app.path().app_config_dir()?);
                if !base.is_absolute() {
                    anyhow::bail!("ARGENLARP_LAUNCHER_HOME must be absolute");
                }
                config::writable_dir(&base)?;
                fs::create_dir_all(&base)?;
                app.manage(Launcher {
                    wrapper_applied: Arc::default(),
                    base: base.clone(),
                    settings_io: Arc::default(),
                    runner: process::Runner::default(),
                    ready: Arc::default(),
                    cancel_runtime: Arc::default(),
                    runtime_operation: Arc::default(),
                    update_operation: Arc::default(),
                    cancel_update: Arc::default(),
                });
                tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                    .data_directory(base.join("webview"))
                    .on_navigation(|url| {
                        (url.scheme() == "tauri" && url.host_str() == Some("localhost"))
                            || (url.scheme() == "http" && url.host_str() == Some("tauri.localhost"))
                            || (cfg!(debug_assertions)
                                && url.scheme() == "http"
                                && url.host_str() == Some("127.0.0.1")
                                && url.port() == Some(1420))
                    })
                    .build()?;
                Ok(())
            })();
            if let Err(error) = result {
                // Tauri panics on a failed setup callback. Report the actual
                // initialization failure and exit through its lifecycle instead.
                eprintln!("ArgenLARP initialization failed: {error:#}");
                app.handle().exit(1);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<Launcher>();
                if state.ready.load(Ordering::Acquire) {
                    let pref = Config::load(&state.base)
                        .map(|c| c.preferences.close_behavior)
                        .unwrap_or_else(|_| "ask".into());
                    api.prevent_close();
                    let _ = window.emit(
                        "close-requested",
                        if state.runner.busy() {
                            pref
                        } else {
                            "idle".into()
                        },
                    );
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            frontend_ready,
            hardware_info,
            mod_inventory,
            pc_setup,
            launch_history,
            configuration_backups,
            backup_configuration,
            restore_configuration,
            list_saves,
            preview_save_zip,
            import_save_zip,
            export_save_zip,
            recover_save_import,
            import_graphics_profile,
            export_graphics_profile,
            check_updates,
            download_update,
            cancel_update_download,
            open_location,
            validate_installation,
            save_config,
            import_legacy_config,
            load_settings,
            save_settings,
            preview_launch,
            start_process,
            process_status,
            stop_process,
            diagnostic_info,
            runtime_version,
            select_vodka_runtime,
            runtime_packages,
            install_runtime,
            cancel_runtime_install,
            runtime_backups,
            restore_runtime,
            import_runtime,
            open_logs,
            open_project,
            confirm_close
        ])
        .run(tauri::generate_context!())
        .expect("ArgenLARP could not start");
}
