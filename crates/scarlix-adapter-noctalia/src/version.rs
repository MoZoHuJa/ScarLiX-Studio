//! Noctalia version detection and declared support range
//! (Milestone H1).
//!
//! Verified facts only (see `docs/adapters/noctalia-verification.md`
//! and `docs/adapters/noctalia-plugin-verification.md`):
//!
//! - The installed binary on hugox reports
//!   `noctalia v5.8.0 (v5.8.0)` for `noctalia --version`.
//! - Support is claimed **only** for 5.8.0 — the one version whose
//!   palette format, plugin manifest and lint behaviour Studio has
//!   actually verified. The declared supported range is therefore
//!   exactly that version, not an invented interval.
//! - For 5.8.0 the supported plugin API range is 3..=63
//!   ([`crate::plugin_api`]). For any other detected version the API
//!   range is reported as unknown, never extrapolated.

use serde::Serialize;

use crate::plugin_api::{MAX_SUPPORTED_PLUGIN_API, MIN_SUPPORTED_PLUGIN_API};
use crate::TESTED_NOCTALIA_VERSION;

/// Declared supported range of this adapter: exactly the tested
/// version. Widening this requires verifying the new version first
/// (installed binary + docs + experiments), per project rules.
pub const SUPPORTED_MIN_VERSION: &str = TESTED_NOCTALIA_VERSION;
pub const SUPPORTED_MAX_VERSION: &str = TESTED_NOCTALIA_VERSION;

/// Assessment of a detected Noctalia version against the declared
/// support range. `status` is `tested`, `untested` or `unknown`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionAssessment {
    pub detected_version: Option<String>,
    pub tested_version: String,
    pub supported_min_version: String,
    pub supported_max_version: String,
    /// Verified plugin API range — present only for the tested
    /// version; `None` means Studio does not claim a range.
    pub plugin_api_min: Option<u32>,
    pub plugin_api_max: Option<u32>,
    pub status: String,
    pub warning: Option<String>,
    pub message: String,
}

/// Parse `noctalia --version` output. Verified shape:
/// `noctalia v5.8.0 (v5.8.0)`. Anything else yields `None` —
/// detection never guesses a version it could not read.
pub fn parse_noctalia_version(output: &str) -> Option<String> {
    output
        .split_whitespace()
        .find_map(|part| {
            let part = part.trim_matches(|c| c == '(' || c == ')');
            part.strip_prefix('v')
        })
        .filter(|v| {
            !v.is_empty()
                && v.chars().all(|c| c.is_ascii_digit() || c == '.')
                && v.matches('.').count() == 2
        })
        .map(str::to_string)
}

/// Assess a detected version. Only the tested version is claimed
/// compatible; a different version is `untested` with an explicit
/// warning (export may still be planned — the user decides — but
/// Studio does not claim it will work there).
pub fn assess_detected_version(detected: Option<&str>) -> VersionAssessment {
    let base = VersionAssessment {
        detected_version: detected.map(str::to_string),
        tested_version: TESTED_NOCTALIA_VERSION.to_string(),
        supported_min_version: SUPPORTED_MIN_VERSION.to_string(),
        supported_max_version: SUPPORTED_MAX_VERSION.to_string(),
        plugin_api_min: None,
        plugin_api_max: None,
        status: String::new(),
        warning: None,
        message: String::new(),
    };
    match detected {
        Some(version) if version == TESTED_NOCTALIA_VERSION => VersionAssessment {
            plugin_api_min: Some(MIN_SUPPORTED_PLUGIN_API),
            plugin_api_max: Some(MAX_SUPPORTED_PLUGIN_API),
            status: "tested".into(),
            message: format!(
                "Noctalia {version} is the version this adapter was verified against \
                 (palette format, plugin manifest, plugin APIs \
                 {MIN_SUPPORTED_PLUGIN_API}..={MAX_SUPPORTED_PLUGIN_API})."
            ),
            ..base
        },
        Some(version) => VersionAssessment {
            status: "untested".into(),
            warning: Some(format!(
                "Detected Noctalia {version}, but this adapter is verified only for \
                 {TESTED_NOCTALIA_VERSION}. Palette/plugin formats and the plugin API \
                 range may differ; exports are planned for {TESTED_NOCTALIA_VERSION} \
                 and compatibility with {version} is not claimed."
            )),
            message: format!(
                "Noctalia {version} detected; declared support is exactly \
                 {SUPPORTED_MIN_VERSION} (tested), so this version is untested."
            ),
            ..base
        },
        None => VersionAssessment {
            status: "unknown".into(),
            warning: Some(
                "Noctalia version could not be detected; compatibility is not claimed.".into(),
            ),
            message: "No detected Noctalia version to assess.".into(),
            ..base
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_verified_version_output() {
        assert_eq!(
            parse_noctalia_version("noctalia v5.8.0 (v5.8.0)"),
            Some("5.8.0".to_string())
        );
        assert_eq!(parse_noctalia_version("noctalia"), None);
        assert_eq!(parse_noctalia_version(""), None);
        assert_eq!(parse_noctalia_version("version 5.8"), None);
    }

    #[test]
    fn tested_version_claims_api_range() {
        let a = assess_detected_version(Some("5.8.0"));
        assert_eq!(a.status, "tested");
        assert_eq!(a.plugin_api_min, Some(3));
        assert_eq!(a.plugin_api_max, Some(63));
        assert!(a.warning.is_none());
    }

    #[test]
    fn other_versions_warn_and_claim_nothing() {
        for version in ["5.7.0", "5.9.0", "6.0.0"] {
            let a = assess_detected_version(Some(version));
            assert_eq!(a.status, "untested", "{version}");
            assert!(a.warning.is_some(), "{version}");
            assert_eq!(a.plugin_api_max, None, "{version}");
        }
        let none = assess_detected_version(None);
        assert_eq!(none.status, "unknown");
        assert!(none.warning.is_some());
    }

    #[test]
    fn declared_range_is_exactly_the_tested_version() {
        assert_eq!(SUPPORTED_MIN_VERSION, TESTED_NOCTALIA_VERSION);
        assert_eq!(SUPPORTED_MAX_VERSION, TESTED_NOCTALIA_VERSION);
    }
}
