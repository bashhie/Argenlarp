//! Read-only ARGENLARP dependency discovery. No inherited VODKA downloads.
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct Component {
    pub name: &'static str,
    pub present: bool,
    pub required: bool,
    pub files: Vec<&'static str>,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub overridden: bool,
}
pub fn list(root: &Path) -> Vec<Component> {
    [
        ("SDL3", false, &["SDL3.dll"][..]),
        ("Direct3D 12 Agility", true, &["D3D12/D3D12Core.dll"][..]),
        (
            "DLSS upscaling",
            false,
            &["dlss/nvngx_dlss.dll", "nvngx_dlss.dll"][..],
        ),
        (
            "AMD FSR",
            false,
            &["fsr/amd_fidelityfx_loader_dx12.dll"][..],
        ),
        (
            "Streamline",
            false,
            &["streamline/sl.interposer.dll", "dlss/sl.interposer.dll"][..],
        ),
        ("XeSS", false, &["xess/libxess.dll"][..]),
    ]
    .into_iter()
    .map(|(name, required, files)| {
        let path = files.iter().map(|f| root.join(f)).find(|p| p.is_file());
        let version = path.as_deref().and_then(crate::hardware::file_version);
        Component {
            name,
            required,
            present: path.is_some(),
            files: files.to_vec(),
            path,
            version,
            overridden: false,
        }
    })
    .collect()
}

/// Report the library folders passed by prepare_command, including explicit
/// overrides. A missing override must never be hidden by a runtime-folder copy.
pub fn for_config(config: &crate::config::Config) -> Vec<Component> {
    let root = config.paths.larp_exe.parent().unwrap_or(Path::new(""));
    let mut components = list(root);
    for (name, directory, file) in [
        ("SDL3", &config.paths.sdl_dir, "SDL3.dll"),
        ("DLSS upscaling", &config.paths.dlss_dir, "nvngx_dlss.dll"),
        (
            "AMD FSR",
            &config.paths.fsr_dir,
            "amd_fidelityfx_loader_dx12.dll",
        ),
        (
            "Streamline",
            &config.paths.streamline_dir,
            "sl.interposer.dll",
        ),
    ] {
        if !directory.as_os_str().is_empty()
            && let Some(component) = components.iter_mut().find(|c| c.name == name)
        {
            let path = directory.join(file);
            component.present = path.is_absolute() && path.is_file();
            component.version = component
                .present
                .then(|| crate::hardware::file_version(&path))
                .flatten();
            component.path = Some(path);
            component.overridden = true;
        }
    }
    if config.paths.streamline_dir.as_os_str().is_empty()
        && !config.paths.dlss_dir.as_os_str().is_empty()
        && let Some(component) = components
            .iter_mut()
            .find(|c| c.name == "Streamline" && !c.present)
    {
        let path = config.paths.dlss_dir.join("sl.interposer.dll");
        if path.is_file() {
            component.present = true;
            component.version = crate::hardware::file_version(&path);
            component.path = Some(path);
            component.overridden = true;
        }
    }
    components
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_library_folder_wins_even_when_its_library_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = crate::config::Config::default();
        config.paths.larp_exe = dir.path().join("argenlarp.exe");
        std::fs::create_dir(dir.path().join("dlss")).unwrap();
        std::fs::write(dir.path().join("dlss/nvngx_dlss.dll"), b"managed sentinel").unwrap();
        assert!(
            for_config(&config)
                .iter()
                .find(|c| c.name == "DLSS upscaling")
                .unwrap()
                .present
        );
        config.paths.dlss_dir = dir.path().join("external");
        let report = for_config(&config);
        let dlss = report.iter().find(|c| c.name == "DLSS upscaling").unwrap();
        assert!(!dlss.present);
        assert!(dlss.overridden);
        assert_eq!(
            dlss.path.as_deref(),
            Some(config.paths.dlss_dir.join("nvngx_dlss.dll").as_path())
        );
        assert_eq!(
            std::fs::read(dir.path().join("dlss/nvngx_dlss.dll")).unwrap(),
            b"managed sentinel"
        );
    }
    #[test]
    fn renderer_library_names_and_streamline_fallbacks_match_the_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = crate::config::Config::default();
        config.paths.larp_exe = dir.path().join("argenlarp.exe");
        config.paths.dlss_dir = dir.path().join("external");
        std::fs::create_dir_all(dir.path().join("xess")).unwrap();
        std::fs::create_dir_all(&config.paths.dlss_dir).unwrap();
        std::fs::write(
            dir.path().join("amd_fidelityfx_loader_dx12.dll"),
            b"not searched by FSR",
        )
        .unwrap();
        std::fs::write(dir.path().join("xess/libxess.dll"), b"XeSS marker").unwrap();
        std::fs::write(
            config.paths.dlss_dir.join("sl.interposer.dll"),
            b"Streamline marker",
        )
        .unwrap();
        let report = for_config(&config);
        assert!(!report.iter().find(|c| c.name == "AMD FSR").unwrap().present);
        assert!(report.iter().find(|c| c.name == "XeSS").unwrap().present);
        assert!(
            report
                .iter()
                .find(|c| c.name == "Streamline")
                .unwrap()
                .present
        );
        config.paths.streamline_dir = dir.path().join("explicit-missing");
        assert!(
            !for_config(&config)
                .iter()
                .find(|c| c.name == "Streamline")
                .unwrap()
                .present
        );
    }
}
