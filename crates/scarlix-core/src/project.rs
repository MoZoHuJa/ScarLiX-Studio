//! SUDP project manifest (`project.sudp.json`), schema
//! `schemas/sudp/project-1.0.0.json`. Unknown top-level fields are
//! preserved in `extra` so compatible minor versions round-trip
//! (guide section 6.1); opening a project never executes content.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::validate::{
    is_reverse_id, is_safe_relative_path, is_semver, is_supported_sudp_version, scan_secrets,
    ValidationError,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectType {
    Theme,
    Widget,
    Plugin,
    Rice,
    Mixed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Author {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMeta {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub version: String,
    #[serde(rename = "type")]
    pub project_type: ProjectType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<Author>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetRef {
    pub adapter_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_constraint: Option<String>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rice: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widgets: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectManifest {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub format: String,
    pub format_version: String,
    pub project: ProjectMeta,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<TargetRef>,
    #[serde(default)]
    pub content: Content,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assets: Vec<String>,
    #[serde(default)]
    pub extensions: BTreeMap<String, serde_json::Value>,
    /// Unknown top-level fields from compatible minor versions.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl ProjectManifest {
    /// Parse from JSON text. Parse errors are returned as a single
    /// validation error; use [`Self::validate`] for semantic checks.
    pub fn from_json(text: &str) -> Result<Self, ValidationError> {
        serde_json::from_str(text)
            .map_err(|e| ValidationError::new("manifest", format!("invalid JSON ({e})")))
    }

    /// Semantic validation mirroring the JSON Schema. Empty = valid.
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.format != "SUDP" {
            errors.push(ValidationError::new("format", "must be \"SUDP\""));
        }
        if !is_supported_sudp_version(&self.format_version) {
            errors.push(ValidationError::new(
                "formatVersion",
                format!(
                    "unsupported SUDP version {:?} (major 1 required)",
                    self.format_version
                ),
            ));
        }
        let p = &self.project;
        if !is_reverse_id(&p.id) {
            errors.push(ValidationError::new(
                "project.id",
                format!("invalid reverse-domain id {:?}", p.id),
            ));
        }
        if p.name.trim().is_empty() {
            errors.push(ValidationError::new("project.name", "required"));
        }
        if !is_semver(&p.version) {
            errors.push(ValidationError::new(
                "project.version",
                format!("invalid semver {:?}", p.version),
            ));
        }
        for (i, t) in self.targets.iter().enumerate() {
            if !is_reverse_id(&t.adapter_id) {
                errors.push(ValidationError::new(
                    format!("targets[{i}].adapterId"),
                    format!("invalid id {:?}", t.adapter_id),
                ));
            }
        }
        let mut paths: Vec<(String, &str)> = Vec::new();
        if let Some(theme) = &self.content.theme {
            paths.push(("content.theme".into(), theme));
        }
        if let Some(rice) = &self.content.rice {
            paths.push(("content.rice".into(), rice));
        }
        for (i, w) in self.content.widgets.iter().enumerate() {
            paths.push((format!("content.widgets[{i}]"), w));
        }
        for (i, w) in self.content.plugins.iter().enumerate() {
            paths.push((format!("content.plugins[{i}]"), w));
        }
        for (i, a) in self.assets.iter().enumerate() {
            paths.push((format!("assets[{i}]"), a));
        }
        for (label, path) in paths {
            if !is_safe_relative_path(path) {
                errors.push(ValidationError::new(
                    label,
                    format!("must be a project-relative path without traversal, got {path:?}"),
                ));
            }
        }
        if let Ok(raw) = serde_json::to_value(self) {
            scan_secrets(&raw, "manifest", &mut errors);
        }
        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> ProjectManifest {
        ProjectManifest::from_json(
            r#"{
                "format": "SUDP",
                "formatVersion": "1.0.0",
                "project": {
                    "id": "org.example.midnight-theme",
                    "name": "Midnight",
                    "version": "1.0.0",
                    "type": "theme"
                },
                "targets": [{"adapterId": "scarlix.noctalia", "required": true}],
                "content": {"theme": "theme/tokens.json"},
                "assets": [],
                "extensions": {}
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn valid_manifest_passes() {
        assert_eq!(valid().validate(), vec![]);
    }

    #[test]
    fn sample_project_on_disk_is_valid() {
        let text = include_str!("../../../examples/themes/midnight/project.sudp.json");
        let manifest = ProjectManifest::from_json(text).unwrap();
        assert_eq!(manifest.validate(), vec![]);
    }

    #[test]
    fn unsupported_major_rejected() {
        let mut m = valid();
        m.format_version = "2.0.0".into();
        assert!(m
            .validate()
            .iter()
            .any(|e| e.message.contains("unsupported SUDP version")));
    }

    #[test]
    fn traversal_and_secrets_rejected() {
        let mut m = valid();
        m.assets = vec!["../../secret".into()];
        m.extensions.insert(
            "provider".into(),
            serde_json::json!({"apiKey": "sk-example"}),
        );
        let errors = m.validate();
        assert!(errors.iter().any(|e| e.message.contains("traversal")));
        assert!(errors.iter().any(|e| e.message.contains("secrets")));
    }

    #[test]
    fn unknown_fields_preserved() {
        let m = ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.1.0",
                "project":{"id":"org.example.x","name":"X","version":"0.1.0","type":"theme"},
                "futureField":{"a":1}}"#,
        )
        .unwrap();
        assert!(m.extra.contains_key("futureField"));
        assert_eq!(m.validate(), vec![]);
    }
}
