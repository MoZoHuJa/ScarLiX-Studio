//! Universal plugin manifest (guide section 10, Milestone E).
//!
//! A plugin is executable behavior, unlike a declarative widget.
//! This model only *describes* it: ScarLiX Studio never executes
//! plugin code when a project is opened, validated or exported
//! (section 10.4). Adapters translate the manifest to the exact
//! upstream format after verification (Noctalia: `plugin.toml`,
//! see docs/adapters/noctalia-plugin-verification.md).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::permissions::is_known_permission;
use crate::validate::{
    is_reverse_id, is_safe_relative_path, is_semver, is_supported_sudp_version, scan_secrets,
    ValidationError,
};

/// Runtime kinds the universal model knows. A kind is a claim about
/// the entrypoint language, not a support claim for any target
/// version — adapters verify and report that separately.
pub const RUNTIME_KINDS: &[&str] = &["noctalia-luau", "quickshell-qml", "wasm", "generic"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRuntime {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_constraint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub manifest_version: String,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    pub runtime: PluginRuntime,
    /// Safe project-relative path to the entry source file.
    pub entrypoint: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    pub targets: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl PluginManifest {
    pub fn from_json(text: &str) -> Result<Self, ValidationError> {
        serde_json::from_str(text)
            .map_err(|e| ValidationError::new("plugin", format!("invalid JSON ({e})")))
    }

    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if !is_supported_sudp_version(&self.manifest_version) {
            errors.push(ValidationError::new(
                "manifestVersion",
                format!(
                    "unsupported plugin manifest version {:?} (major 1 required)",
                    self.manifest_version
                ),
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
        if !RUNTIME_KINDS.contains(&self.runtime.kind.as_str()) {
            errors.push(ValidationError::new(
                "runtime.kind",
                format!(
                    "unknown runtime kind {:?}; known: {RUNTIME_KINDS:?}",
                    self.runtime.kind
                ),
            ));
        }
        if !is_safe_relative_path(&self.entrypoint) {
            errors.push(ValidationError::new(
                "entrypoint",
                "must be a project-relative path without traversal",
            ));
        } else {
            // The entrypoint extension must match the declared runtime
            // language; a mismatch means the manifest lies about what
            // would run on the target.
            let expected = match self.runtime.kind.as_str() {
                "noctalia-luau" => Some(".luau"),
                "quickshell-qml" => Some(".qml"),
                "wasm" => Some(".wasm"),
                _ => None,
            };
            if let Some(ext) = expected {
                if !self.entrypoint.ends_with(ext) {
                    errors.push(ValidationError::new(
                        "entrypoint",
                        format!(
                            "runtime {} entrypoint must end with {ext}, got {:?}",
                            self.runtime.kind, self.entrypoint
                        ),
                    ));
                }
            }
        }
        let mut seen: Vec<&str> = Vec::new();
        for (i, permission) in self.permissions.iter().enumerate() {
            if seen.contains(&permission.as_str()) {
                errors.push(ValidationError::new(
                    format!("permissions[{i}]"),
                    format!("duplicate permission {permission:?}"),
                ));
            }
            seen.push(permission);
            if !is_known_permission(permission) {
                errors.push(ValidationError::new(
                    format!("permissions[{i}]"),
                    format!("unknown permission {permission:?}"),
                ));
            }
        }
        if self.targets.is_empty() {
            errors.push(ValidationError::new(
                "targets",
                "at least one target is required",
            ));
        }
        for (i, target) in self.targets.iter().enumerate() {
            let valid = !target.is_empty()
                && target
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            if !valid {
                errors.push(ValidationError::new(
                    format!("targets[{i}]"),
                    format!("invalid target id {target:?}"),
                ));
            }
        }
        if self.runtime.kind == "noctalia-luau" && !self.targets.iter().any(|t| t == "noctalia") {
            errors.push(ValidationError::new(
                "targets",
                "runtime noctalia-luau requires the \"noctalia\" target",
            ));
        }
        if let Ok(raw) = serde_json::to_value(self) {
            scan_secrets(&raw, "plugin", &mut errors);
        }
        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PluginManifest {
        PluginManifest::from_json(include_str!(
            "../../../examples/plugins/example-plugin/plugin.json"
        ))
        .unwrap()
    }

    #[test]
    fn sample_plugin_is_valid() {
        assert_eq!(sample().validate(), vec![]);
    }

    #[test]
    fn traversal_entrypoint_and_extension_mismatch_rejected() {
        let mut p = sample();
        p.entrypoint = "../evil.luau".into();
        assert!(p.validate().iter().any(|e| e.path == "entrypoint"));
        let mut p = sample();
        p.entrypoint = "src/main.lua".into();
        assert!(p
            .validate()
            .iter()
            .any(|e| e.message.contains("must end with .luau")));
    }

    #[test]
    fn unknown_permission_and_runtime_rejected() {
        let mut p = sample();
        p.permissions = vec!["root.everything".into()];
        p.runtime.kind = "native-dylib".into();
        let errors = p.validate();
        assert!(errors
            .iter()
            .any(|e| e.message.contains("unknown permission")));
        assert!(errors
            .iter()
            .any(|e| e.message.contains("unknown runtime kind")));
    }
}
