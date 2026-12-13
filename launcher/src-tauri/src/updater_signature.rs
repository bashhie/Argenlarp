//! ArgenLARP publisher authentication. Inspired by Whiskey v0.1.1's signed
//! checksum boundary; independently implemented using Ed25519. No foreign key.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    repository: String,
    tag: String,
    assets: Vec<Member>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    name: String,
    bytes: u64,
    sha256: String,
}

fn hex<const N: usize>(text: &str) -> Result<[u8; N]> {
    ensure!(text.len() == N * 2 && text.is_ascii(), "Invalid publisher key/signature encoding");
    let mut out = [0; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2*i..2*i+2], 16)?;
    }
    Ok(out)
}

pub fn trusted_key() -> Result<[u8; 32]> {
    hex(option_env!("ARGENLARP_UPDATE_ED25519_PUBLIC_KEY").context(
        "This build has no trusted ArgenLARP update publisher key. Install an authenticated release manually; the current installation is preserved.")?)
}

pub fn verify(key: &[u8; 32], bytes: &[u8], signature: &str, tag: &str,
              name: &str, size: u64, sha256: &str) -> Result<()> {
    ensure!(bytes.len() <= 32 * 1024, "Signed update manifest exceeds 32 KiB");
    let signature = hex::<64>(signature.trim())?;
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(bytes, &signature).map_err(|_| anyhow::anyhow!("ArgenLARP publisher signature verification failed"))?;
    let manifest: Manifest = serde_json::from_slice(bytes)?;
    ensure!(manifest.repository == "bashhie/Argenlarp" && manifest.tag == tag,
        "Signed update identifies another repository or release");
    let mut seen = std::collections::HashSet::new();
    for asset in &manifest.assets {
        ensure!(seen.insert(asset.name.to_ascii_lowercase()), "Duplicate signed update asset");
    }
    ensure!(manifest.assets.iter().any(|asset| asset.name == name && asset.bytes == size
        && asset.sha256 == sha256 && sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit())),
        "Selected package differs from the authenticated publisher manifest");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn signature_binds_identity_tag_package_size_and_hash_and_rejects_tampering() {
        // Disposable deterministic test identity, never a production trust root.
        let key = Ed25519KeyPair::from_seed_unchecked(&[42; 32]).unwrap();
        let public: [u8; 32] = key.public_key().as_ref().try_into().unwrap();
        let hash = "a".repeat(64);
        let bytes = serde_json::to_vec(&serde_json::json!({"repository":"bashhie/Argenlarp", "tag":"v-test",
            "assets":[{"name":"ArgenLARP.zip","bytes":123,"sha256":hash}]})).unwrap();
        let sig: String = key.sign(&bytes).as_ref().iter().map(|b| format!("{b:02x}")).collect();
        assert!(verify(&public, &bytes, &sig, "v-test", "ArgenLARP.zip", 123, &hash).is_ok());
        for (tag, name, size, digest) in [("wrong", "ArgenLARP.zip", 123, hash.as_str()),
            ("v-test", "Other.zip", 123, hash.as_str()), ("v-test", "ArgenLARP.zip", 124, hash.as_str()),
            ("v-test", "ArgenLARP.zip", 123, "bad")] {
            assert!(verify(&public, &bytes, &sig, tag, name, size, digest).is_err());
        }
        assert!(verify(&[1; 32], &bytes, &sig, "v-test", "ArgenLARP.zip", 123, &hash).is_err());
        let mut changed = bytes.clone(); changed.push(b' ');
        assert!(verify(&public, &changed, &sig, "v-test", "ArgenLARP.zip", 123, &hash).is_err());
        assert!(verify(&public, &bytes, "00", "v-test", "ArgenLARP.zip", 123, &hash).is_err());
    }
}
