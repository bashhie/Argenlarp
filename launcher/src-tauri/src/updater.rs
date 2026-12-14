//! Official GitHub Releases only. Stage verified packages for manual upgrades;
//! never run a downloaded executable or overwrite the running installation.
use anyhow::{Context, Result, ensure};
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{AppHandle, Emitter};
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://api.github.com/repos/bashhie/Argenlarp/releases?per_page=12";
const MAX_PACKAGE: u64 = 512 * 1024 * 1024;
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: u64,
    pub name: String,
    pub bytes: u64,
    pub sha256: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub id: u64,
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub prerelease: bool,
    pub published: String,
    pub assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct ApiAsset {
    id: u64,
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}
#[derive(Deserialize)]
struct ApiRelease {
    id: u64,
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    assets: Vec<ApiAsset>,
}

fn authenticate(release: &ApiRelease, asset: &ApiAsset, hash: &str) -> Result<()> {
    let key = crate::updater_signature::trusted_key()?;
    let metadata = |name: &str| -> Result<Vec<u8>> {
        let entry = release.assets.iter().find(|a| a.name == name)
            .with_context(|| format!("Release lacks authenticated update metadata: {name}"))?;
        let url = Url::parse(&entry.browser_download_url)?;
        ensure!(url.scheme() == "https" && url.host_str() == Some("github.com")
            && url.path().starts_with("/bashhie/Argenlarp/releases/download/"), "Untrusted signature source");
        let mut bytes = Vec::new();
        client()?.get(url).send()?.error_for_status()?.take(32 * 1024 + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 32 * 1024, "Update authentication metadata exceeds its limit");
        Ok(bytes)
    };
    let manifest = metadata("ArgenLARP-Update-Manifest.json")?;
    let signature = metadata("ArgenLARP-Update-Manifest.sig")?;
    crate::updater_signature::verify(&key, &manifest, std::str::from_utf8(&signature)?,
        &release.tag_name, &asset.name, asset.size, hash)
}
fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent(concat!("ArgenLARP-Launcher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .redirect(Policy::custom(|attempt| {
            let url = attempt.url();
            if attempt.previous().len() > 5
                || url.scheme() != "https"
                || ![
                    "api.github.com",
                    "github.com",
                    "release-assets.githubusercontent.com",
                    "objects.githubusercontent.com",
                ]
                .contains(&url.host_str().unwrap_or(""))
            {
                attempt.error("Untrusted update redirect")
            } else {
                attempt.follow()
            }
        }))
        .build()?)
}
fn releases() -> Result<Vec<ApiRelease>> {
    let response = client()?
        .get(RELEASES)
        .header("Accept", "application/vnd.github+json")
        .send()?
        .error_for_status()
        .context("GitHub release check failed (rate limit or network error)")?;
    let mut bytes = Vec::new();
    response.take(2 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 2 * 1024 * 1024,
        "Release response exceeds 2 MiB"
    );
    Ok(serde_json::from_slice(&bytes)?)
}
fn sha(digest: Option<&str>) -> Option<String> {
    let hash = digest?.strip_prefix("sha256:")?;
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hash.to_ascii_lowercase())
}
fn package(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("argenlarp")
        && (name.ends_with(".zip") || name.ends_with("-setup.exe"))
        && !name.contains(['/', '\\'])
        && name.len() <= 120
}
pub fn check(preview: bool) -> Result<Vec<Release>> {
    Ok(releases()?
        .into_iter()
        .filter(|r| !r.draft && (preview || !r.prerelease))
        .map(|r| Release {
            id: r.id,
            name: r.name.unwrap_or_else(|| r.tag_name.clone()),
            tag: r.tag_name,
            notes: r.body.unwrap_or_default(),
            prerelease: r.prerelease,
            published: r.published_at.unwrap_or_default(),
            assets: r
                .assets
                .into_iter()
                .filter(|a| package(&a.name))
                .map(|a| Asset {
                    id: a.id,
                    name: a.name,
                    bytes: a.size,
                    sha256: sha(a.digest.as_deref()),
                })
                .collect(),
        })
        .collect())
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    id: &'static str,
    message: &'static str,
    bytes: u64,
    total: u64,
}
pub fn download(
    base: &Path,
    app: &AppHandle,
    asset_id: u64,
    expected: &str,
    cancel: &AtomicBool,
) -> Result<PathBuf> {
    // Re-fetch official metadata; the frontend cannot supply a download URL/hash.
    let releases = releases()?;
    let release = releases
        .iter()
        .find(|r| !r.draft && r.assets.iter().any(|a| a.id == asset_id))
        .context("The selected release asset is no longer available")?;
    let asset = release.assets.iter().find(|a| a.id == asset_id)
        .context("The selected release asset is no longer available")?;
    ensure!(
        package(&asset.name) && asset.size > 0 && asset.size <= MAX_PACKAGE,
        "Unsupported update package"
    );
    let hash = sha(asset.digest.as_deref()).context(
        "This release has no published SHA-256 digest. Download verification is unavailable.",
    )?;
    ensure!(
        hash == expected,
        "The release digest changed. Check releases again before downloading."
    );
    authenticate(release, asset, &hash)?;
    let url = Url::parse(&asset.browser_download_url)?;
    ensure!(
        url.scheme() == "https"
            && url.host_str() == Some("github.com")
            && url
                .path()
                .starts_with("/bashhie/Argenlarp/releases/download/"),
        "Untrusted release source"
    );
    let directory = base.join("updates");
    fs::create_dir_all(&directory)?;
    crate::disk_space::preflight(&directory, asset.size)?;
    let destination = directory.join(format!("{}-{}", asset.id, asset.name));
    let mut file = tempfile::NamedTempFile::new_in(&directory)?;
    let mut response = client()?.get(url).send()?.error_for_status()?;
    ensure!(
        response.content_length().is_none_or(|n| n == asset.size),
        "Update download length does not match GitHub metadata"
    );
    let (mut received, mut digest) = (0, Sha256::new());
    let mut buffer = [0u8; 64 * 1024];
    let mut reported = std::time::Instant::now();
    loop {
        ensure!(
            !cancel.load(Ordering::Acquire),
            "Update download cancelled; previous installation preserved"
        );
        let count = response.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        received += count as u64;
        ensure!(
            received <= asset.size && received <= MAX_PACKAGE,
            "Update exceeds its declared size"
        );
        digest.update(&buffer[..count]);
        file.write_all(&buffer[..count])?;
        if reported.elapsed() >= Duration::from_millis(100) {
            let _ = app.emit(
                "update-progress",
                Progress {
                    id: "update",
                    message: "Downloading official release",
                    bytes: received,
                    total: asset.size,
                },
            );
            reported = std::time::Instant::now();
        }
    }
    ensure!(!cancel.load(Ordering::Acquire), "Update download cancelled");
    ensure!(
        received == asset.size && format!("{:x}", digest.finalize()) == hash,
        "Update SHA-256 verification failed. The partial package was discarded."
    );
    file.as_file().sync_all()?;
    file.persist(&destination)?;
    let receipt = serde_json::json!({"source":asset.browser_download_url,"sha256":hash,"bytes":received,"verifiedAt":crate::history::now(),"publisher":"ArgenLARP Ed25519 build-time trust root","release":release.tag_name,"installation":"manual; configuration stays in launcher home"});
    crate::settings::atomic_write(
        &destination.with_extension("verified.json"),
        &serde_json::to_vec_pretty(&receipt)?,
    )?;
    let _ = app.emit(
        "update-progress",
        Progress {
            id: "update",
            message: "Publisher signature and SHA-256 verified · ready for manual upgrade",
            bytes: received,
            total: asset.size,
        },
    );
    Ok(destination)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_integrity_and_asset_names_are_strict() {
        assert!(sha(Some("sha256:bad")).is_none());
        assert!(sha(Some(&format!("sha256:{}", "a".repeat(64)))).is_some());
        assert!(package("ArgenLARP-V1-Windows-x64.zip"));
        assert!(!package("../ArgenLARP.zip"));
        assert!(!package("other-launcher.exe"));
    }
}
