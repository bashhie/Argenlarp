//! Identity adapter for the reviewed VODKA v0.7.0-derived ArgenLARP runtime.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

pub const VERSION: &str = "0.7.0";
pub const COMMIT: &str = "ad61e45734ef790fe2de3f16e425eb566e48fc2d";
pub const TAG: &str = "v0.7.0";
pub const EXECUTABLE: &str = "argenlarp.exe";
pub const CLI_VERSION: &str = "argenlarp 3.0.0-rc.1+vodka.0.7.0";

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Integration {
    pub configuration_schema: u32,
    pub runtime_provider: String,
    pub runtime_version: String,
    pub runtime_commit: String,
}
impl Default for Integration {
    fn default() -> Self {
        Self {
            configuration_schema: 1,
            runtime_provider: "vodka".into(),
            runtime_version: VERSION.into(),
            runtime_commit: COMMIT.into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Member {
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
    pub required: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Manifest {
    pub configuration_schema: u32,
    pub runtime_provider: String,
    pub runtime_version: String,
    pub runtime_commit: String,
    pub runtime_tag: String,
    pub source_commit: String,
    pub source_tree: String,
    pub runtime_executable: String,
    pub runtime_sha256: String,
    pub cli_version: String,
    pub target_architecture: String,
    pub origin: String,
    pub build_id: String,
    pub integration_patch_sha256: String,
    pub f10_integration: bool,
    pub runtime_binary_is_pristine: bool,
    pub verification_timestamp: String,
    pub dependency_manifest: Vec<Member>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub executable: PathBuf,
    pub manifest_path: PathBuf,
    pub manifest: Manifest,
}

pub fn resolve(path: &Path) -> Result<PathBuf> {
    let exe = if path.is_dir() {
        let portable = path.join("runtime").join(EXECUTABLE);
        if portable.is_file() {
            portable
        } else {
            path.join(EXECUTABLE)
        }
    } else {
        path.to_owned()
    };
    crate::config::validate_path("larpExe", &exe)?;
    let resolved = exe.canonicalize()?;
    crate::config::validate_path("larpExe", &resolved)?;
    Ok(resolved)
}

pub fn discover(configured: &Path, portable: &Path, selected: &Path) -> Option<PathBuf> {
    [
        configured.to_owned(),
        portable.join("runtime").join(EXECUTABLE),
        selected.join("runtime").join(EXECUTABLE),
        selected.join(EXECUTABLE),
    ]
    .into_iter()
    .filter(|p| !p.as_os_str().is_empty())
    .find_map(|p| resolve(&p).ok())
}

fn trusted_hash(hash: &str) -> bool {
    option_env!("ARGENLARP_VODKA_SHA256")
        .is_some_and(|pin| pin.len() == 64 && hash.eq_ignore_ascii_case(pin))
}

fn trusted_source(commit: &str, tree: &str) -> bool {
    let valid = |value: &str| value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit());
    valid(commit) && valid(tree)
        && option_env!("ARGENLARP_RUNTIME_SOURCE_COMMIT").is_some_and(|pin| pin == commit)
        && option_env!("ARGENLARP_RUNTIME_SOURCE_TREE").is_some_and(|pin| pin == tree)
}

pub fn verify(exe: &Path, dependencies: bool) -> Result<Identity> {
    let exe = resolve(exe)?;
    let root = exe.parent().context("Runtime has no parent")?;
    let manifest_path = root.join("runtime-manifest.json");
    ensure!(
        fs::metadata(&manifest_path)?.len() <= 1024 * 1024,
        "Runtime manifest exceeds 1 MiB"
    );
    let manifest: Manifest = serde_json::from_slice(&fs::read(&manifest_path)?)
        .context("Read runtime-manifest.json from the verified ArgenLARP VODKA installation")?;
    ensure!(
        manifest.origin == "derived-source-build",
        "Runtime must be built from pinned VODKA with the ArgenLARP F10 patch"
    );
    let expected = option_env!("ARGENLARP_VODKA_MANIFEST_SHA256")
        .context("This launcher has no approved source-build manifest")?;
    ensure!(
        crate::runtime_install::hash(fs::File::open(&manifest_path)?)?
            .eq_ignore_ascii_case(expected),
        "Source-build manifest differs from the build-approved input"
    );
    ensure!(
        manifest.configuration_schema == 1
            && manifest.runtime_provider == "vodka"
            && manifest.runtime_version == VERSION
            && manifest.runtime_commit == COMMIT
            && manifest.runtime_tag == TAG
            && manifest.runtime_executable == EXECUTABLE
            && manifest.cli_version == CLI_VERSION
            && manifest.f10_integration
            && !manifest.runtime_binary_is_pristine
            && manifest.integration_patch_sha256.len() == 64
            && manifest
                .integration_patch_sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
            && manifest.target_architecture == "x86_64-pc-windows-msvc",
        "Runtime manifest does not match the pinned VODKA release"
    );
    ensure!(
        trusted_hash(&manifest.runtime_sha256),
        "Runtime SHA-256 is not an approved ArgenLARP F10 source build for this launcher"
    );
    ensure!(trusted_source(&manifest.source_commit, &manifest.source_tree),
        "Runtime source revision differs from this launcher's approved candidate");
    ensure!(
        crate::runtime_install::hash(fs::File::open(&exe)?)?
            .eq_ignore_ascii_case(&manifest.runtime_sha256),
        "argenlarp.exe SHA-256 mismatch"
    );
    let integration = format!(
        "ARGENLARP-INTEGRATION:{};",
        manifest.integration_patch_sha256
    );
    ensure!(
        fs::read(&exe)?
            .windows(integration.len())
            .any(|w| w == integration.as_bytes()),
        "Runtime is missing the approved ArgenLARP F10 integration identity"
    );
    for name in ["larp.exe", "vodka.exe", "vodka-launcher.exe"] {
        ensure!(
            !root.join(name).exists(),
            "Foreign executable in ArgenLARP runtime: {name}"
        );
    }
    let marker = format!("VODKA-BUILD-ID:{};", manifest.build_id);
    let executable_bytes = fs::read(&exe)?;
    ensure!(
        valid_build_id(&manifest.build_id, &manifest.source_commit)
            && executable_bytes
                .windows(marker.len())
                .any(|w| w == marker.as_bytes()),
        "VODKA commit build marker does not match the manifest"
    );
    if dependencies {
        ensure!(
            manifest
                .dependency_manifest
                .iter()
                .any(|m| m.path == Path::new("D3D12/D3D12Core.dll") && m.required),
            "Manifest must include the required Agility runtime"
        );
        ensure!(
            manifest
                .dependency_manifest
                .iter()
                .any(|m| m.path.starts_with("shader-replace") && m.required),
            "Manifest must include the matching upstream shaders"
        );
        let mut seen = std::collections::HashSet::new();
        for member in &manifest.dependency_manifest {
            ensure!(
                !member.path.file_name().is_some_and(|n| [
                    "larp.exe",
                    "vodka.exe",
                    "vodka-launcher.exe"
                ]
                .iter()
                .any(|old| n.eq_ignore_ascii_case(old))),
                "Foreign executable in runtime manifest"
            );
            ensure!(
                !member.path.as_os_str().is_empty()
                    && member
                        .path
                        .components()
                        .all(|p| matches!(p, Component::Normal(_)))
                    && seen.insert(member.path.to_string_lossy().to_lowercase()),
                "Invalid or duplicate runtime manifest member"
            );
            let path = root.join(&member.path);
            if !member.required && !path.exists() {
                continue;
            }
            ensure!(
                path.canonicalize()?.starts_with(root),
                "Runtime member escapes installation"
            );
            ensure!(
                fs::metadata(&path)?.len() == member.bytes
                    && crate::runtime_install::hash(fs::File::open(&path)?)?
                        .eq_ignore_ascii_case(&member.sha256),
                "Runtime component missing or hash mismatch: {}",
                member.path.display()
            );
        }
    }
    Ok(Identity {
        executable: exe,
        manifest_path,
        manifest,
    })
}

fn valid_build_id(id: &str, source: &str) -> bool {
    source.len() == 40 && source.bytes().all(|b| b.is_ascii_hexdigit())
        && id.len() <= 128
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
        && (id.starts_with(&format!("{}-", &COMMIT[..12]))
            || id == format!("argenlarp-{}", &source[..12]))
}

/// Human-readable upstream observations prove only the named milestone.
pub fn milestone(text: &str) -> Option<(&'static str, &'static str)> {
    if text.contains("vodka build") && text.contains("VODKA-BUILD-ID:") {
        Some((
            "INITIALIZATION_STARTED",
            "Verified VODKA process is initializing",
        ))
    } else if text.starts_with("mapped at      ") {
        Some((
            "ENGINE_INITIALIZED",
            "VODKA mapped the game image; gameplay is not yet established",
        ))
    } else if text.contains("host device: D3D12 device made") {
        Some(("ADAPTER_INITIALIZED", "VODKA created its D3D12 device"))
    } else if text.contains("swap chain: presenting to a window") {
        Some((
            "PRESENTATION_INITIALIZED",
            "VODKA created the swap chain; first rendered frame is unverified",
        ))
    } else {
        None
    }
}

pub fn validate_graphics(values: &crate::settings::Values) -> Result<()> {
    let active = values
        .get("frame_generation")
        .is_some_and(|v| !["off", "default"].contains(&v.as_str()));
    ensure!(
        !(active && values.get("upscaler").is_some_and(|v| v == "off")),
        "Frame generation requires an active VODKA upscaler"
    );
    ensure!(
        !(active
            && values.get("frame_generator").is_some_and(|v| v == "fsr")
            && values
                .get("frame_generation")
                .is_some_and(|v| !["2x", "default"].contains(&v.as_str()))),
        "VODKA FSR frame generation supports 2x"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_identity_requires_both_exact_build_inputs() {
        assert!(!trusted_source("", ""));
        assert!(!trusted_source(&"0".repeat(40), &"0".repeat(40)));
        assert!(!trusted_source("7835edb", &"0".repeat(40)));
        assert!(!trusted_source(&"x".repeat(40), &"0".repeat(40)));
        assert!(valid_build_id("ad61e45734ef-baseline-20261213", COMMIT));
        assert!(!valid_build_id("dev", COMMIT));
        assert!(!valid_build_id("ad61e45734ef-unsafe;marker", COMMIT));
        assert!(!valid_build_id("ad61e45734ef-build", ""));
    }
    #[test]
    fn renamed_foreign_binary_and_unknown_hash_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        fs::copy(
            std::env::current_exe().unwrap(),
            dir.path().join("larp.exe"),
        )
        .unwrap();
        assert!(resolve(&dir.path().join("larp.exe")).is_err());
        fs::copy(
            std::env::current_exe().unwrap(),
            dir.path().join(EXECUTABLE),
        )
        .unwrap();
        assert!(verify(&dir.path().join(EXECUTABLE), false).is_err());
        fs::copy(
            std::env::current_exe().unwrap(),
            dir.path().join("vodka.exe"),
        )
        .unwrap();
        assert!(resolve(&dir.path().join("vodka.exe")).is_err());
        assert!(!trusted_hash(&"0".repeat(64)));
        assert!(!trusted_hash(
            "a1cdb4bcc922100ee138f37417f5cfd5a1d8b52086bb39308131bcde8b663f77"
        ));
    }
    #[test]
    fn portable_discovery_supports_spaces_unicode_and_configured_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let portable = dir.path().join("Córdoba 漢字 & portable");
        fs::create_dir_all(portable.join("runtime")).unwrap();
        let exe = portable.join("runtime/argenlarp.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        assert_eq!(
            discover(Path::new(""), &portable, dir.path()),
            Some(exe.canonicalize().unwrap())
        );
        assert!(resolve(&dir.path().join("missing.exe")).is_err());
        assert_eq!(resolve(&portable).unwrap(), exe.canonicalize().unwrap());
    }
    #[test]
    fn lifecycle_observations_never_fabricate_gameplay_or_accept_old_protocol() {
        assert_eq!(milestone("ARGENLARP_STATUS 1 RUNTIME_INITIALIZED"), None);
        assert_eq!(milestone("process started"), None);
        assert_eq!(
            milestone(" INFO host device: D3D12 device made").unwrap().0,
            "ADAPTER_INITIALIZED"
        );
        assert_eq!(
            milestone(" INFO swap chain: presenting to a window")
                .unwrap()
                .0,
            "PRESENTATION_INITIALIZED"
        );
    }
}
