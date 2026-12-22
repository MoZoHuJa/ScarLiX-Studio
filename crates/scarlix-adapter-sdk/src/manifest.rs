//! Adapter manifest (guide section 7.2), schema
//! `schemas/adapter/adapter-1.0.0.json`. Capabilities are declared
//! per feature; version support is claimed only for tested versions.

use scarlix_core::validate::{is_reverse_id, is_semver, ValidationError};
use serde::{Deserialize, Serialize};

use crate::SDK_VERSION;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureSupport {
    #[serde(default)]
    pub validate: bool,
    #[serde(default)]
    pub export: bool,
    #[serde(default)]
    pub preview: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallationSupport {
    #[serde(default)]
    pub plan: bool,
    #[serde(default)]
    pub apply: bool,
    #[serde(default)]
    pub uninstall_plan: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestCapabilities {
    #[serde(default)]
    pub environment_detection: bool,
    #[serde(default)]
    pub theme: FeatureSupport,
    #[serde(default)]
    pub widget: FeatureSupport,
    #[serde(default)]
    pub plugin: FeatureSupport,
    #[serde(default)]
    pub installation: InstallationSupport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entrypoint {
    /// `builtin` in the MVP (ADR-005).
    pub kind: String,
    pub module: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetVersion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<String>,
    /// Versions actually tested. Empty = no version claim.
    #[serde(default)]
    pub tested: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetRef {
    pub id: String,
    #[serde(default)]
    pub version: TargetVersion,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterManifest {
    pub manifest_version: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub sdk_compatibility: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: String,
    pub entrypoint: Entrypoint,
    #[serde(default)]
    pub capabilities: ManifestCapabilities,
    #[serde(default)]
    pub targets: Vec<TargetRef>,
    /// Permission vocabulary (guide section 15.3). Declared here,
    /// enforced by the host, shown to the user before enabling.
    #[serde(default)]
    pub permissions: Vec<String>,
}

fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut it = v.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next()?.parse().ok()?;
    let patch = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Minimal constraint check: space-separated `>=`, `<=`, `>`, `<`,
/// `=` comparators against semver, e.g. `>=1.0.0 <2.0.0`.
pub fn version_satisfies(version: &str, constraint: &str) -> bool {
    let Some(v) = parse_version(version) else {
        return false;
    };
    constraint.split_whitespace().all(|part| {
        let (op, rest) = if let Some(r) = part.strip_prefix(">=") {
            (">=", r)
        } else if let Some(r) = part.strip_prefix("<=") {
            ("<=", r)
        } else if let Some(r) = part.strip_prefix('>') {
            (">", r)
        } else if let Some(r) = part.strip_prefix('<') {
            ("<", r)
        } else if let Some(r) = part.strip_prefix('=') {
            ("=", r)
        } else {
            ("=", part)
        };
        match parse_version(rest) {
            Some(bound) => match op {
                ">=" => v >= bound,
                "<=" => v <= bound,
                ">" => v > bound,
                "<" => v < bound,
                _ => v == bound,
            },
            None => false,
        }
    })
}

impl AdapterManifest {
    pub fn sdk_compatible(&self) -> bool {
        version_satisfies(SDK_VERSION, &self.sdk_compatibility)
    }

    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.manifest_version != "1.0.0" {
            errors.push(ValidationError::new(
                "manifestVersion",
                format!("unsupported manifest version {:?}", self.manifest_version),
            ));
        }
        if !is_reverse_id(&self.id) {
            errors.push(ValidationError::new(
                "id",
                format!("invalid reverse-domain id {:?}", self.id),
            ));
        }
        if self.name.trim().is_empty() {
            errors.push(ValidationError::new("name", "required"));
        }
        if !is_semver(&self.version) {
            errors.push(ValidationError::new(
                "version",
                format!("invalid semver {:?}", self.version),
            ));
        }
        if !self.sdk_compatible() {
            errors.push(ValidationError::new(
                "sdkCompatibility",
                format!(
                    "adapter requires SDK {:?}, this SDK is {SDK_VERSION}",
                    self.sdk_compatibility
                ),
            ));
        }
        if self.entrypoint.kind != "builtin" {
            errors.push(ValidationError::new(
                "entrypoint.kind",
                "only builtin adapters are supported in the MVP (ADR-005)",
            ));
        }
        for (i, target) in self.targets.iter().enumerate() {
            for tested in &target.version.tested {
                if !is_semver(tested) {
                    errors.push(ValidationError::new(
                        format!("targets[{i}].version.tested"),
                        format!("invalid tested version {tested:?}"),
                    ));
                }
            }
        }
        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constraint_check() {
        assert!(version_satisfies("1.0.0", ">=1.0.0 <2.0.0"));
        assert!(!version_satisfies("2.0.0", ">=1.0.0 <2.0.0"));
        assert!(!version_satisfies("0.9.0", ">=1.0.0"));
        assert!(version_satisfies("1.2.3", "=1.2.3"));
        assert!(!version_satisfies("1.2.3", "nonsense"));
    }
}
