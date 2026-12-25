//! Noctalia plugin API versioning (Milestone G).
//!
//! Verified facts only (see
//! `docs/adapters/noctalia-plugin-verification.md`):
//!
//! - `plugin_api` in `plugin.toml` is the **oldest** API level the
//!   plugin requires; levels are cumulative, so the value stays at
//!   the minimum until the plugin adopts a newer capability. Real
//!   community plugins declare levels like 13/19/42/52 because they
//!   use newer capabilities — that does not make a scaffold declaring
//!   the minimum outdated; it makes it compatible with more shells.
//! - Noctalia 5.8.0 (installed on hugox, `noctalia --version`)
//!   supports plugin APIs **3 through 63** (upstream manifest docs
//!   current at verification; 5.8.0 release notes: "Plugin API
//!   version 63"). Support is claimed only for 5.8.0.
//! - `noctalia plugins lint` does **not** enforce the API range
//!   (999 passed), so Studio validates the range itself and never
//!   relies on lint for it.
//!
//! The scaffold's own capabilities (manifest, `[[widget]]` entry,
//! string setting, `setUpdateInterval`/`setGlyph`/`setText`/
//! `getConfig`) are all base-level, so the default emitted level is
//! the minimum, 3. A user may explicitly target a higher level (for
//! example when they plan to add newer Luau calls by hand); Studio
//! validates it against the tested range and reports compatibility
//! for a named target version instead of guessing mappings for
//! versions it has not verified.

use scarlix_core::ProjectError;
use serde::Serialize;

use crate::TESTED_NOCTALIA_VERSION;

/// Oldest plugin API level Noctalia supports (verified for 5.8.0).
pub const MIN_SUPPORTED_PLUGIN_API: u32 = 3;
/// Newest plugin API level of the tested Noctalia 5.8.0.
pub const MAX_SUPPORTED_PLUGIN_API: u32 = 63;
/// Level the generated scaffold needs: everything it emits is
/// documented at the base level.
pub const SCAFFOLD_PLUGIN_API: u32 = 3;

/// Compatibility assessment of a required plugin API level against a
/// target Noctalia version. `status` is `compatible`,
/// `incompatible` or `unknown` (target version not verified by
/// Studio — no mapping is invented for it).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginApiAssessment {
    pub required_api: u32,
    pub scaffold_api: u32,
    pub min_supported_api: u32,
    pub max_supported_api: u32,
    pub tested_noctalia_version: String,
    pub target_version: Option<String>,
    pub status: String,
    pub message: String,
}

/// Validate a user-chosen required API level for scaffold export.
/// Below the supported minimum is invalid; above the tested maximum
/// is refused with a compatibility error rather than emitted blindly.
pub fn validate_required_plugin_api(required_api: u32) -> Result<(), ProjectError> {
    if required_api < MIN_SUPPORTED_PLUGIN_API {
        return Err(ProjectError::new(
            "PLUGIN_API_INVALID",
            format!(
                "plugin_api {required_api} is below the oldest supported level {MIN_SUPPORTED_PLUGIN_API}"
            ),
        ));
    }
    if required_api > MAX_SUPPORTED_PLUGIN_API {
        return Err(ProjectError::new(
            "PLUGIN_API_UNSUPPORTED",
            format!(
                "plugin_api {required_api} exceeds the newest level {MAX_SUPPORTED_PLUGIN_API} \
                 supported by the tested Noctalia {TESTED_NOCTALIA_VERSION}; \
                 Studio does not emit manifests for unverified API levels"
            ),
        ));
    }
    Ok(())
}

/// Assess `required_api` against `target_version`. Only the tested
/// version has a verified API range; any other version is reported
/// as `unknown`, never guessed.
pub fn assess_plugin_api(required_api: u32, target_version: Option<&str>) -> PluginApiAssessment {
    let base = PluginApiAssessment {
        required_api,
        scaffold_api: SCAFFOLD_PLUGIN_API,
        min_supported_api: MIN_SUPPORTED_PLUGIN_API,
        max_supported_api: MAX_SUPPORTED_PLUGIN_API,
        tested_noctalia_version: TESTED_NOCTALIA_VERSION.to_string(),
        target_version: target_version.map(str::to_string),
        status: String::new(),
        message: String::new(),
    };
    if required_api < MIN_SUPPORTED_PLUGIN_API {
        return PluginApiAssessment {
            status: "incompatible".into(),
            message: format!(
                "plugin_api {required_api} is below the oldest supported level {MIN_SUPPORTED_PLUGIN_API}."
            ),
            ..base
        };
    }
    match target_version {
        None | Some(TESTED_NOCTALIA_VERSION) => {
            if required_api <= MAX_SUPPORTED_PLUGIN_API {
                PluginApiAssessment {
                    status: "compatible".into(),
                    message: format!(
                        "Noctalia {TESTED_NOCTALIA_VERSION} supports plugin APIs {MIN_SUPPORTED_PLUGIN_API}..={MAX_SUPPORTED_PLUGIN_API}; \
                         plugin_api is the oldest level required, so {required_api} also runs on newer shells."
                    ),
                    ..base
                }
            } else {
                PluginApiAssessment {
                    status: "incompatible".into(),
                    message: format!(
                        "plugin_api {required_api} exceeds the newest level {MAX_SUPPORTED_PLUGIN_API} \
                         of Noctalia {TESTED_NOCTALIA_VERSION}; the plugin could not be enabled there."
                    ),
                    ..base
                }
            }
        }
        Some(other) => PluginApiAssessment {
            status: "unknown".into(),
            message: format!(
                "Studio has verified the plugin API range only for Noctalia {TESTED_NOCTALIA_VERSION} \
                 ({MIN_SUPPORTED_PLUGIN_API}..={MAX_SUPPORTED_PLUGIN_API}); compatibility with {other} is not claimed."
            ),
            ..base
        },
    }
}

/// Extract the declared `plugin_api` level from `plugin.toml` text
/// (root-level integer key). Returns `None` when absent or malformed;
/// used to assess existing manifests without executing anything.
pub fn parse_plugin_api(plugin_toml: &str) -> Option<u32> {
    for line in plugin_toml.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            // Root keys end at the first table header.
            break;
        }
        if let Some(rest) = line.strip_prefix("plugin_api") {
            let rest = rest.trim_start();
            if let Some(value) = rest.strip_prefix('=') {
                let value = value.split('#').next()?.trim();
                return value.parse::<u32>().ok();
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffold_level_is_minimum_and_compatible() {
        let a = assess_plugin_api(SCAFFOLD_PLUGIN_API, None);
        assert_eq!(a.status, "compatible");
        assert_eq!(a.min_supported_api, 3);
        assert_eq!(a.max_supported_api, 63);
        validate_required_plugin_api(SCAFFOLD_PLUGIN_API).unwrap();
    }

    #[test]
    fn real_world_levels_assess_against_tested_range() {
        // Levels observed in real community plugins (analysis
        // 2026-12-23): all inside the tested 3..=63 range.
        for level in [13, 19, 42, 52, 63] {
            assert_eq!(
                assess_plugin_api(level, Some("5.8.0")).status,
                "compatible",
                "level {level}"
            );
            validate_required_plugin_api(level).unwrap();
        }
    }

    #[test]
    fn out_of_range_levels_refused() {
        assert_eq!(
            validate_required_plugin_api(2).unwrap_err().code,
            "PLUGIN_API_INVALID"
        );
        assert_eq!(
            validate_required_plugin_api(64).unwrap_err().code,
            "PLUGIN_API_UNSUPPORTED"
        );
        assert_eq!(assess_plugin_api(999, None).status, "incompatible");
        assert_eq!(assess_plugin_api(1, None).status, "incompatible");
    }

    #[test]
    fn untested_target_version_is_unknown_not_guessed() {
        let a = assess_plugin_api(3, Some("5.9.0"));
        assert_eq!(a.status, "unknown");
        assert!(a.message.contains("not claimed"));
    }

    #[test]
    fn parse_plugin_api_from_manifest() {
        assert_eq!(
            parse_plugin_api("id = \"a/b\"\nplugin_api = 42 # comment\n[[widget]]\n"),
            Some(42)
        );
        assert_eq!(parse_plugin_api("id = \"a/b\"\n"), None);
        // A plugin_api inside a table is not the root declaration.
        assert_eq!(parse_plugin_api("[[widget]]\nplugin_api = 9\n"), None);
        assert_eq!(parse_plugin_api("plugin_api = \"3\"\n"), None);
    }
}
