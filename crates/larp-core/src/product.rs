//! ArgenLARP product identity and integration provenance.
//!
//! Runtime compatibility names such as `larp.exe`, `LARP_*`, and the existing
//! cache layout are intentionally not changed here. This module owns the
//! product-facing identity that can evolve without breaking those contracts.

/// The user-facing product name.
pub const NAME: &str = "ArgenLARP";
/// The release line used by the launcher and release tooling.
pub const VERSION: &str = "2.0.0-rc.1";
/// The upstream source repository used as an engineering reference.
pub const UPSTREAM_REPOSITORY: &str = "https://github.com/skuza-oss/vodka";
/// Exact upstream revision cloned for this integration.
pub const UPSTREAM_COMMIT: &str = "901ec6ca149c3440dbd732abfc98f64d00438ffe";
/// Upstream tag at the cloned revision.
pub const UPSTREAM_TAG: &str = "v0.5.4";
/// Date on which the reference clone was recorded.
pub const INTEGRATION_DATE: &str = "2026-12-10";

/// A stable, non-sensitive runtime identity line for diagnostics and launcher
/// process validation.
pub fn runtime_identity() -> String {
    format!("{NAME} runtime {VERSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_identity_is_argenlarp_and_has_pinned_provenance() {
        assert_eq!(NAME, "ArgenLARP");
        assert_eq!(VERSION, "2.0.0-rc.1");
        assert_eq!(UPSTREAM_TAG, "v0.5.4");
        assert_eq!(UPSTREAM_COMMIT.len(), 40);
        assert!(UPSTREAM_COMMIT.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(runtime_identity().starts_with("ArgenLARP runtime "));
    }
}
