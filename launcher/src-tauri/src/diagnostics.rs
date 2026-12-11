//! Bounded, on-demand diagnostics. Never traverses or changes game content.
use crate::{config::Config, process, runtimes, settings};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheInfo {
    exists: bool,
    sampled_files: u64,
    sampled_bytes: u64,
    truncated: bool,
}
fn cache_info(root: &Path) -> CacheInfo {
    let start = Instant::now();
    let mut dirs = vec![root.to_owned()];
    let mut result = CacheInfo {
        exists: root.is_dir(),
        sampled_files: 0,
        sampled_bytes: 0,
        truncated: false,
    };
    let mut visited = 0;
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 4096 || start.elapsed() > Duration::from_millis(200) {
                result.truncated = true;
                return result;
            }
            let Ok(meta) = entry.path().symlink_metadata() else {
                continue;
            };
            // Do not follow reparse points / symlinks out of the selected cache.
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    continue;
                }
            }
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                dirs.push(entry.path())
            } else if meta.is_file() {
                result.sampled_files += 1;
                result.sampled_bytes += meta.len();
            }
        }
    }
    result
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    pub runtime_identity: Option<crate::vodka::Identity>,
    pub runtime_identity_error: Option<String>,
    pub components: Vec<runtimes::Component>,
    pub cache: CacheInfo,
    pub log_path: PathBuf,
    pub log_bytes: u64,
    pub settings_path: PathBuf,
    pub caches: Vec<CacheLocation>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheLocation {
    label: &'static str,
    path: PathBuf,
    source: &'static str,
    sample: CacheInfo,
}
pub fn pipeline_cache(config: &Config) -> Result<(PathBuf, &'static str)> {
    let (path, source) = if !config.paths.pipeline_cache.as_os_str().is_empty() {
        (
            config.paths.pipeline_cache.clone(),
            "Launcher path override",
        )
    } else {
        let text = settings::read_optional(&crate::compatibility::settings_path(config)?)?;
        match settings::pipeline_cache_override(&text) {
            Some(path) => (PathBuf::from(path), "Runtime settings.ini"),
            None => (config.paths.cache_dir.join("pipelines"), "Runtime default"),
        }
    };
    // The child starts with the selected runtime folder as its working directory.
    let path = if path.is_relative() {
        config
            .paths
            .larp_exe
            .parent()
            .context("Choose a runtime to resolve this relative cache path")?
            .join(path)
    } else {
        path
    };
    Ok((path, source))
}
pub fn inspect(base: &Path, config: &Config) -> Result<Diagnostics> {
    config.validate_data_paths()?;
    let log_path = base.join("logs/launcher.log");
    let (pipeline, source) = pipeline_cache(config)?;
    let caches = [
        (
            "Translated shaders",
            config.paths.cache_dir.join("shaders"),
            "Runtime cache directory",
        ),
        ("Pipeline cache", pipeline, source),
    ]
    .into_iter()
    .map(|(label, path, source)| CacheLocation {
        sample: cache_info(&path),
        label,
        path,
        source,
    })
    .collect();
    let identity = crate::vodka::verify(&config.paths.larp_exe, true);
    let runtime_identity_error = identity.as_ref().err().map(|e| format!("{e:#}"));
    Ok(Diagnostics {
        runtime_identity: identity.ok(),
        runtime_identity_error,
        components: runtimes::for_config(config),
        cache: cache_info(&config.paths.cache_dir),
        log_bytes: fs::metadata(&log_path).map_or(0, |m| m.len()),
        log_path,
        settings_path: crate::compatibility::settings_path(config)?,
        caches,
    })
}
pub fn runtime_version(config: &Config) -> Result<String> {
    let identity = crate::vodka::verify(&config.paths.larp_exe, false)?;
    let root = process::runtime_dir(&config.paths.larp_exe)?;
    let mut command = process::command(&config.paths.larp_exe);
    command
        .arg("--version")
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("LARP_")
        {
            command.env_remove(key);
        }
    }
    // A version check must not adopt or change existing runtime logging settings.
    command.env("LARP_LOG", "off");
    let mut child = command.spawn().context("Reading runtime version")?;
    let stdout = child.stdout.take().context("Runtime stdout unavailable")?;
    let (send, recv) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.take(4096).read_to_end(&mut bytes);
        let _ = send.send(bytes);
    });
    let start = Instant::now();
    loop {
        if let Some(exit) = child.try_wait()? {
            ensure!(exit.success(), "Runtime version check exited with {exit}");
            break;
        }
        if start.elapsed() > Duration::from_secs(3) {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("Runtime --version timed out after 3 seconds")
        }
        thread::sleep(Duration::from_millis(25));
    }
    let bytes = recv
        .recv_timeout(Duration::from_millis(300))
        .context("Runtime version output unavailable")?;
    let text = String::from_utf8_lossy(&bytes).trim().to_owned();
    ensure!(
        text == identity.manifest.cli_version && text.len() < 256,
        "Executable did not report the pinned VODKA CLI identity"
    );
    Ok(format!(
        "ArgenLARP F10 · VODKA v{} · {} · {}",
        identity.manifest.runtime_version,
        &identity.manifest.runtime_commit[..12],
        text
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_scan_is_read_only_and_bounded() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a"), b"abc").unwrap();
        let info = cache_info(dir.path());
        assert_eq!(info.sampled_bytes, 3);
        assert_eq!(info.sampled_files, 1);
        assert!(!info.truncated);
        assert_eq!(fs::read(dir.path().join("a")).unwrap(), b"abc");
    }
    #[test]
    fn cache_dashboard_respects_runtime_precedence_and_preserves_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        config.paths.data_dir = dir.path().join("data");
        config.paths.cache_dir = dir.path().join("cache");
        config.paths.larp_exe = dir.path().join("runtime/argenlarp.exe");
        let ini = crate::compatibility::settings_path(&config).unwrap();
        let text =
            "\u{feff}[layer]\npipeline_cache_dir=old\npipeline_cache_dir=\"relative-pso\" ; keep\n";
        settings::atomic_write(&ini, text.as_bytes()).unwrap();
        assert_eq!(
            pipeline_cache(&config).unwrap(),
            (
                dir.path().join("runtime/relative-pso"),
                "Runtime settings.ini"
            )
        );
        config.paths.pipeline_cache = dir.path().join("explicit");
        assert_eq!(
            pipeline_cache(&config).unwrap().0,
            config.paths.pipeline_cache
        );
        config.paths.pipeline_cache.clear();
        settings::atomic_write(
            &ini,
            format!("{text}pipeline_cache_dir=DEFAULT\n").as_bytes(),
        )
        .unwrap();
        assert_eq!(
            pipeline_cache(&config).unwrap().0,
            config.paths.cache_dir.join("pipelines")
        );
        assert!(!config.paths.cache_dir.exists());
        assert!(fs::read_to_string(ini).unwrap().contains("; keep"));
    }
}
