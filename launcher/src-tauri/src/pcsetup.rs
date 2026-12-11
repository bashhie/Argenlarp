//! On-demand, read-only Windows compatibility checks. Independently implemented
//! after reviewing VODKA's PC Setup at 9ce1d88; no OS changes or elevation.
use crate::{
    compatibility,
    config::{self, Config},
    diagnostics, hardware, process, runtimes, settings,
};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    id: String,
    title: String,
    status: &'static str,
    detail: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    label: &'static str,
    path: PathBuf,
    free_bytes: Option<u64>,
    total_bytes: Option<u64>,
    writable: Option<bool>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub hardware: hardware::Hardware,
    checks: Vec<Check>,
    storage: Vec<Storage>,
    physical_cores: Option<usize>,
    instructions: Vec<&'static str>,
    commit_limit: Option<u64>,
    commit_available: Option<u64>,
    pagefile: Option<String>,
    hags: Option<u32>,
    captured_at: u64,
}
fn check(
    checks: &mut Vec<Check>,
    id: &str,
    title: &str,
    status: &'static str,
    detail: impl Into<String>,
) {
    checks.push(Check {
        id: id.into(),
        title: title.into(),
        status,
        detail: detail.into(),
    });
}
fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64)
}

pub fn inspect(config: &Config) -> Setup {
    let hardware = hardware::detect();
    let mut checks = Vec::new();
    let install = config::installation(config);
    check(
        &mut checks,
        "installation",
        "Game installation",
        if install.ready { "OK" } else { "MISSING" },
        install.message,
    );
    let configuration = config
        .validate()
        .and_then(|()| config.validate_data_paths())
        .and_then(|()| {
            let root = config.paths.larp_exe.parent().unwrap_or(Path::new(""));
            compatibility::plan(config, root, process::Kind::Play)?.ensure_supported()
        });
    check(
        &mut checks,
        "configuration",
        "Runtime configuration",
        if configuration.is_ok() {
            "OK"
        } else {
            "WARNING"
        },
        configuration.err().map_or_else(
            || "Separate data/cache folders and supported configuration values.".into(),
            |e| e.to_string(),
        ),
    );
    if let Ok(path) = compatibility::settings_path(config) {
        match settings::snapshot(&path) {
            Ok(snapshot) if !snapshot.warnings.is_empty() => check(
                &mut checks,
                "stored-settings",
                "Stored graphics values",
                "WARNING",
                snapshot.warnings.join("\n"),
            ),
            Err(error) => check(
                &mut checks,
                "stored-settings",
                "Stored graphics values",
                "WARNING",
                format!("Cannot read settings.ini: {error:#}"),
            ),
            _ => {}
        }
    }
    for (i, gpu) in hardware.adapters.iter().enumerate() {
        check(
            &mut checks,
            &format!("d3d12-{i}"),
            &format!("{} · Direct3D 12", gpu.name),
            if gpu.d3d12 { "OK" } else { "UNSUPPORTED" },
            if gpu.d3d12 {
                "Created a feature-level 12.0 device using Windows D3D12. The game's Agility SDK may expose additional capabilities."
            } else {
                "Windows could not create a feature-level 12.0 device on this adapter. Update its driver or use a compatible adapter."
            },
        );
        check(
            &mut checks,
            &format!("dxr-{i}"),
            "Hardware ray tracing",
            if gpu
                .raytracing_tier
                .as_deref()
                .is_some_and(|v| v != "Unsupported")
            {
                "OK"
            } else {
                "WARNING"
            },
            format!(
                "DXR tier: {}. The runtime decides which ray-tracing path to use; no unsupported RT switch is forced.",
                gpu.raytracing_tier.as_deref().unwrap_or("Not reported")
            ),
        );
        check(
            &mut checks,
            &format!("memory-{i}"),
            "Graphics memory advisor",
            if gpu.dedicated_bytes < 7 * (1 << 30) {
                "RECOMMENDED"
            } else {
                "OK"
            },
            if gpu.dedicated_bytes < 7 * (1 << 30) {
                format!(
                    "{} dedicated. Consider Series S and reduced texture detail to lower memory pressure; this is a suggestion, not a measured performance guarantee.",
                    gib(gpu.dedicated_bytes)
                )
            } else {
                format!(
                    "{} dedicated; {} shared capacity. Shared capacity is not dedicated VRAM or current usage.",
                    gib(gpu.dedicated_bytes),
                    gib(gpu.shared_bytes)
                )
            },
        );
    }
    if hardware.adapters.is_empty() {
        check(
            &mut checks,
            "gpu",
            "Physical GPU",
            "MISSING",
            "DXGI returned no physical adapter. Remote sessions may hide hardware capabilities.",
        );
    }
    if let Some(ram) = hardware.memory_bytes {
        check(
            &mut checks,
            "ram",
            "System memory",
            if ram < 16 * (1 << 30) {
                "RECOMMENDED"
            } else {
                "OK"
            },
            format!(
                "{} installed. Shader translation and the game share the Windows commit limit.",
                gib(ram)
            ),
        );
    }
    let runtime = config.paths.larp_exe.parent().unwrap_or(Path::new(""));
    let system = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .map(|p| p.join("System32"));
    for name in ["MSVCP140.dll", "VCRUNTIME140.dll"] {
        let path = [
            Some(runtime.join(name)),
            system.as_ref().map(|p| p.join(name)),
        ]
        .into_iter()
        .flatten()
        .find(|p| p.is_file());
        check(&mut checks,name,"Visual C++ x64 runtime",if path.is_some() { "OK" } else { "MISSING" },path.map_or_else(||format!("{name} not found beside the runtime or in System32. Install the Microsoft Visual C++ 2015–2022 x64 Redistributable from Microsoft's official support page."),|p| format!("{name} found · version {}. Presence/version inspection does not load this DLL.",hardware::file_version(&p).unwrap_or_else(||"not reported".into()))));
    }
    for c in runtimes::for_config(config) {
        check(
            &mut checks,
            c.name,
            c.name,
            if c.present {
                "OK"
            } else if c.required {
                "MISSING"
            } else {
                "RECOMMENDED"
            },
            if c.present {
                format!(
                    "{} · version {}{}. Presence/version inspection does not verify integrity or hardware support. Runtimes verifies managed copies; explicit overrides stay in their selected folders.",
                    c.path.as_deref().unwrap_or(Path::new("")).display(),
                    c.version.as_deref().unwrap_or("not reported"),
                    if c.overridden {
                        " · selected override"
                    } else {
                        ""
                    }
                )
            } else {
                format!(
                    "Library not found{}. Install this component on Runtimes if your selected features require it. SDL is an optional controller backend; Agility enables capabilities unavailable in older Windows D3D12 runtimes.",
                    c.path
                        .as_ref()
                        .filter(|_| c.overridden)
                        .map_or(String::new(), |p| format!(
                            " at the selected override {}",
                            p.display()
                        ))
                )
            },
        );
    }
    let (hags, pagefile, commit_limit, commit_available) = windows_state();
    check(
        &mut checks,
        "hags",
        "Hardware-accelerated GPU scheduling",
        match hags {
            Some(2) => "OK",
            Some(1) => "RECOMMENDED",
            _ => "WARNING",
        },
        match hags {
            Some(2) => {
                "Enabled in the Windows registry. Windows may need a restart after a recent change; registry state does not prove activation."
            }
            Some(1) => {
                "Disabled in Windows. Some frame-generation paths need HAGS. Change it through Windows Graphics settings if required; administrator approval and a restart may be needed."
            }
            _ => {
                "Windows default or not reported. Check System → Display → Graphics for the effective state. Nothing is changed by this scan."
            }
        },
    );
    check(
        &mut checks,
        "pagefile",
        "Pagefile and commit capacity",
        if pagefile.as_deref().is_some_and(|s| !s.is_empty()) {
            "OK"
        } else {
            "WARNING"
        },
        format!(
            "{} Commit limit: {}; available: {}. If allocation failures occur, review the system-managed pagefile in Windows Advanced System Settings; changes may require administrator approval and a restart.",
            pagefile
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("Configuration not reported."),
            commit_limit
                .map(gib)
                .unwrap_or_else(|| "Not reported".into()),
            commit_available
                .map(gib)
                .unwrap_or_else(|| "Not reported".into())
        ),
    );
    let mut storage = Vec::new();
    for (label, path, writable) in [
        ("Game installation", &config.paths.game_dir, false),
        ("Runtime folder", &runtime.to_path_buf(), false),
        ("Runtime data", &config.paths.data_dir, true),
        ("Shader / runtime cache", &config.paths.cache_dir, true),
    ] {
        let item = storage_info(label, path, writable);
        if let Some(free) = item.free_bytes {
            check(
                &mut checks,
                label,
                &format!("{label} · free space"),
                if free < 10 * (1 << 30) {
                    "WARNING"
                } else {
                    "OK"
                },
                format!(
                    "{} available on this volume. Cache growth and pagefile growth need free disk space.",
                    gib(free)
                ),
            );
        }
        if item.writable == Some(false) {
            check(
                &mut checks,
                &format!("write-{label}"),
                label,
                "WARNING",
                "A temporary write probe in the nearest existing parent failed. Choose a writable directory; no existing files were changed.",
            );
        }
        storage.push(item);
    }
    if let Ok((pipeline, _)) = diagnostics::pipeline_cache(config) {
        storage.push(storage_info("Pipeline cache", &pipeline, true));
    }
    #[cfg(target_arch = "x86_64")]
    let instructions = [
        ("SSE4.2", std::is_x86_feature_detected!("sse4.2")),
        ("AVX", std::is_x86_feature_detected!("avx")),
        ("AVX2", std::is_x86_feature_detected!("avx2")),
        ("FMA", std::is_x86_feature_detected!("fma")),
    ]
    .into_iter()
    .filter_map(|(name, found)| found.then_some(name))
    .collect();
    #[cfg(not(target_arch = "x86_64"))]
    let instructions = Vec::new();
    Setup {
        hardware,
        checks,
        storage,
        physical_cores: physical_cores(),
        instructions,
        commit_limit,
        commit_available,
        pagefile,
        hags,
        captured_at: crate::history::now(),
    }
}

fn storage_info(label: &'static str, path: &Path, writable: bool) -> Storage {
    let parent = path.ancestors().find(|p| p.is_dir());
    let (free_bytes, total_bytes) = parent.map(disk_space).unwrap_or((None, None));
    let writable = if writable {
        Some(
            config::writable_dir(path).is_ok()
                && parent.is_some_and(|p| tempfile::NamedTempFile::new_in(p).is_ok()),
        )
    } else {
        None
    };
    Storage {
        label,
        path: path.into(),
        free_bytes,
        total_bytes,
        writable,
    }
}

#[cfg(windows)]
fn disk_space(path: &Path) -> (Option<u64>, Option<u64>) {
    use std::os::windows::ffi::OsStrExt;
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::PCWSTR};
    let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let (mut free, mut total) = (0, 0);
    // SAFETY: path is NUL terminated and output pointers remain valid during the call.
    unsafe {
        if GetDiskFreeSpaceExW(
            PCWSTR(path.as_ptr()),
            Some(&mut free),
            Some(&mut total),
            None,
        )
        .is_ok()
        {
            (Some(free), Some(total))
        } else {
            (None, None)
        }
    }
}
#[cfg(not(windows))]
fn disk_space(_: &Path) -> (Option<u64>, Option<u64>) {
    (None, None)
}

#[cfg(windows)]
fn registry(key: &str, value: &str) -> Option<Vec<u16>> {
    use windows::{Win32::System::Registry::*, core::PCWSTR};
    let key: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
    let value: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let mut bytes = 0u32;
    // SAFETY: a bounded UTF-16 buffer is allocated after querying the byte count.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_ANY,
            None,
            None,
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
        if bytes > 64 * 1024 {
            return None;
        }
        let mut buffer = vec![0u16; (bytes as usize).div_ceil(2) + 1];
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_ANY,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
        buffer.truncate((bytes as usize).div_ceil(2));
        Some(buffer)
    }
}
#[cfg(windows)]
fn windows_state() -> (Option<u32>, Option<String>, Option<u64>, Option<u64>) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let hags = registry(
        r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
        "HwSchMode",
    )
    .filter(|v| v.len() >= 2)
    .map(|v| v[0] as u32 | ((v[1] as u32) << 16));
    let pagefile = registry(
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management",
        "PagingFiles",
    )
    .map(|v| {
        v.split(|c| *c == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect::<Vec<_>>()
            .join("; ")
    });
    let mut memory = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the API fills the initialized structure of the documented size.
    let memory = unsafe { GlobalMemoryStatusEx(&mut memory) }
        .ok()
        .map(|()| memory);
    (
        hags,
        pagefile,
        memory.map(|m| m.ullTotalPageFile),
        memory.map(|m| m.ullAvailPageFile),
    )
}
#[cfg(not(windows))]
fn windows_state() -> (Option<u32>, Option<String>, Option<u64>, Option<u64>) {
    (None, None, None, None)
}

#[cfg(windows)]
fn physical_cores() -> Option<usize> {
    use windows::Win32::System::SystemInformation::*;
    let mut size = 0;
    // SAFETY: OS-sized, aligned buffer; structures are read using OS record sizes.
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut size);
        if size == 0 || size > 1024 * 1024 {
            return None;
        }
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(buffer.as_mut_ptr().cast()),
            &mut size,
        )
        .ok()?;
        let bytes = std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), size as usize);
        let (mut offset, mut cores) = (0, 0);
        while offset + 8 <= bytes.len() {
            let length =
                u32::from_ne_bytes(bytes[offset + 4..offset + 8].try_into().ok()?) as usize;
            if length < 8 || offset + length > bytes.len() {
                return None;
            }
            cores += 1;
            offset += length;
        }
        Some(cores)
    }
}
#[cfg(not(windows))]
fn physical_cores() -> Option<usize> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn storage_probe_keeps_existing_files_and_removes_its_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("keep"), "original").unwrap();
        let report = storage_info("Test", &dir.path().join("future"), true);
        assert_eq!(report.writable, Some(true));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("keep")).unwrap(),
            "original"
        );
    }
}
