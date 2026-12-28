//! Universal widget descriptor (guide section 9, Milestone E).
//!
//! A descriptor declares *intent* only: data sources from an
//! allowlisted provider registry, a refresh policy, presentation
//! components bound to those sources, settings and accessibility
//! metadata. It can never declare arbitrary command execution
//! (section 9.4) — forbidden keys are rejected anywhere in the JSON,
//! and every data source must match the registry's type, unit and
//! required permission exactly.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::permissions::is_known_permission;
use crate::storage::ProjectError;
use crate::theme_engine::{
    adapter_export_manifest_json, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use crate::validate::{
    is_reverse_id, is_safe_relative_path, is_semver, is_supported_sudp_version, scan_secrets,
    ValidationError,
};

/// Allowlisted data providers: (id, value type, unit, permission).
/// Adapters report per-provider support; a descriptor referencing a
/// provider outside this registry is invalid, not "unknown".
pub const DATA_PROVIDERS: &[(&str, &str, Option<&str>, &str)] = &[
    (
        "cpu.usage",
        "number",
        Some("percent"),
        "system.metrics.read",
    ),
    (
        "cpu.temperature",
        "number",
        Some("celsius"),
        "system.metrics.read",
    ),
    (
        "memory.used",
        "number",
        Some("bytes"),
        "system.metrics.read",
    ),
    (
        "memory.total",
        "number",
        Some("bytes"),
        "system.metrics.read",
    ),
    (
        "gpu.usage",
        "number",
        Some("percent"),
        "system.metrics.read",
    ),
    (
        "gpu.temperature",
        "number",
        Some("celsius"),
        "system.metrics.read",
    ),
    (
        "network.throughput",
        "number",
        Some("bytesPerSecond"),
        "system.metrics.read",
    ),
    (
        "battery.level",
        "number",
        Some("percent"),
        "system.metrics.read",
    ),
    ("battery.charging", "boolean", None, "system.metrics.read"),
    ("clock.time", "string", Some("text"), "system.metrics.read"),
    ("media.title", "string", Some("text"), "system.metrics.read"),
    ("media.playing", "boolean", None, "system.metrics.read"),
    (
        "weather.temperature",
        "number",
        Some("celsius"),
        "network.http",
    ),
    ("weather.condition", "string", Some("text"), "network.http"),
    // Milestone W: Docker service widget (local backend, read-only
    // unix socket; never a frontend or WASM data path).
    (
        "docker.containers.running",
        "number",
        Some("count"),
        "docker.containers.read",
    ),
    (
        "docker.containers.total",
        "number",
        Some("count"),
        "docker.containers.read",
    ),
    (
        "docker.containers.names",
        "string",
        Some("text"),
        "docker.containers.read",
    ),
    (
        "custom.text",
        "string",
        Some("text"),
        "filesystem.project.read",
    ),
];

pub const COMPONENT_TYPES: &[&str] =
    &["metric", "text", "image", "status", "progress", "separator"];
pub const LAYOUTS: &[&str] = &["vertical", "horizontal", "grid"];
pub const FORMATS: &[&str] = &["percent", "bytes", "number", "text", "duration"];

/// Keys that would turn a declarative descriptor into code execution.
const FORBIDDEN_KEYS: &[&str] = &[
    "command",
    "exec",
    "shell",
    "script",
    "subprocess",
    "spawn",
    "eval",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshPolicy {
    pub minimum_interval_ms: u64,
    pub default_interval_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataSource {
    pub id: String,
    #[serde(rename = "type")]
    pub value_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub permission: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetComponent {
    #[serde(rename = "type")]
    pub component_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_binding: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Color as a *token role* (Milestone M2), never a raw hex value:
    /// the widget recolors with the theme. Must be a known role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_role: Option<String>,
}

/// Color roles a widget component may reference: the required theme
/// roles plus the semantic extras themes commonly carry.
pub const COLOR_ROLES: &[&str] = &[
    "background",
    "surface",
    "surfaceElevated",
    "primary",
    "secondary",
    "accent",
    "text",
    "textMuted",
    "border",
    "success",
    "warning",
    "danger",
];

/// Placement of a widget in the layer under the shell (Milestone M2).
/// Declarative only: an adapter maps anchor/layer to its target, or
/// reports `unknown`; nothing here executes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetLayer {
    /// `top-left`, `top-right`, `bottom-left`, `bottom-right`, `center`.
    pub anchor: String,
    #[serde(default)]
    pub offset_x: i64,
    #[serde(default)]
    pub offset_y: i64,
    /// `background` (under windows) or `bottom` (above wallpaper,
    /// under the shell panels). Never `top`/`overlay`: widgets must
    /// not cover the shell or dialogs.
    #[serde(default = "default_layer")]
    pub layer: String,
    /// Output name intent; `None` = every output. Machine-specific,
    /// highlighted on import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

fn default_layer() -> String {
    "bottom".to_string()
}

pub const WIDGET_ANCHORS: &[&str] = &[
    "top-left",
    "top-right",
    "bottom-left",
    "bottom-right",
    "center",
];
pub const WIDGET_LAYERS: &[&str] = &["background", "bottom"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Presentation {
    pub layout: String,
    pub components: Vec<WidgetComponent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetSetting {
    pub key: String,
    #[serde(rename = "type")]
    pub setting_type: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accessibility {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetDescriptor {
    pub schema_version: String,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub refresh: RefreshPolicy,
    pub data: Vec<DataSource>,
    pub presentation: Presentation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<WidgetSetting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessibility: Option<Accessibility>,
    /// Layer-under-shell placement (Milestone M2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<WidgetLayer>,
    /// Target-specific generation hints, namespaced by adapter id.
    #[serde(default)]
    pub targets: BTreeMap<String, serde_json::Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn scan_forbidden(value: &serde_json::Value, path: &str, errors: &mut Vec<ValidationError>) {
    match value {
        serde_json::Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                scan_forbidden(item, &format!("{path}[{i}]"), errors);
            }
        }
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                if FORBIDDEN_KEYS.contains(&k.to_ascii_lowercase().as_str()) {
                    errors.push(ValidationError::new(
                        format!("{path}.{k}"),
                        "arbitrary command execution is not allowed in a widget descriptor",
                    ));
                }
                scan_forbidden(v, &format!("{path}.{k}"), errors);
            }
        }
        _ => {}
    }
}

impl WidgetDescriptor {
    pub fn from_json(text: &str) -> Result<Self, ValidationError> {
        serde_json::from_str(text)
            .map_err(|e| ValidationError::new("widget", format!("invalid JSON ({e})")))
    }

    /// Permissions the descriptor requires, deduplicated, sorted.
    pub fn required_permissions(&self) -> Vec<String> {
        let mut perms: Vec<String> = self.data.iter().map(|d| d.permission.clone()).collect();
        perms.sort();
        perms.dedup();
        perms
    }

    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if !is_supported_sudp_version(&self.schema_version) {
            errors.push(ValidationError::new(
                "schemaVersion",
                format!(
                    "unsupported widget schema version {:?} (major 1 required)",
                    self.schema_version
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
        let r = &self.refresh;
        if !(100..=60_000).contains(&r.minimum_interval_ms) {
            errors.push(ValidationError::new(
                "refresh.minimumIntervalMs",
                "must be between 100 and 60000 ms",
            ));
        }
        if r.default_interval_ms < r.minimum_interval_ms || r.default_interval_ms > 3_600_000 {
            errors.push(ValidationError::new(
                "refresh.defaultIntervalMs",
                "must be at least minimumIntervalMs and at most 3600000 ms",
            ));
        }
        if self.data.is_empty() {
            errors.push(ValidationError::new(
                "data",
                "at least one data source is required",
            ));
        }
        let mut seen: Vec<&str> = Vec::new();
        for (i, source) in self.data.iter().enumerate() {
            let path = format!("data[{i}]");
            if seen.contains(&source.id.as_str()) {
                errors.push(ValidationError::new(
                    format!("{path}.id"),
                    format!("duplicate data source {:?}", source.id),
                ));
            }
            seen.push(&source.id);
            match DATA_PROVIDERS.iter().find(|(id, _, _, _)| *id == source.id) {
                None => errors.push(ValidationError::new(
                    format!("{path}.id"),
                    format!(
                        "unknown data provider {:?}; only allowlisted providers are allowed",
                        source.id
                    ),
                )),
                Some((_, value_type, unit, permission)) => {
                    if source.value_type != *value_type {
                        errors.push(ValidationError::new(
                            format!("{path}.type"),
                            format!(
                                "provider {} produces {value_type}, not {:?}",
                                source.id, source.value_type
                            ),
                        ));
                    }
                    if source.unit.as_deref() != *unit {
                        errors.push(ValidationError::new(
                            format!("{path}.unit"),
                            format!(
                                "provider {} unit is {:?}, not {:?}",
                                source.id, unit, source.unit
                            ),
                        ));
                    }
                    if source.permission != *permission {
                        errors.push(ValidationError::new(
                            format!("{path}.permission"),
                            format!(
                                "provider {} requires permission {permission:?}, not {:?}",
                                source.id, source.permission
                            ),
                        ));
                    }
                }
            }
            if !is_known_permission(&source.permission) {
                errors.push(ValidationError::new(
                    format!("{path}.permission"),
                    format!("unknown permission {:?}", source.permission),
                ));
            }
        }
        if !LAYOUTS.contains(&self.presentation.layout.as_str()) {
            errors.push(ValidationError::new(
                "presentation.layout",
                format!("must be one of {LAYOUTS:?}"),
            ));
        }
        if self.presentation.components.is_empty() {
            errors.push(ValidationError::new(
                "presentation.components",
                "at least one component is required",
            ));
        }
        for (i, component) in self.presentation.components.iter().enumerate() {
            let path = format!("presentation.components[{i}]");
            if !COMPONENT_TYPES.contains(&component.component_type.as_str()) {
                errors.push(ValidationError::new(
                    format!("{path}.type"),
                    format!(
                        "unknown component type {:?}; allowed: {COMPONENT_TYPES:?}",
                        component.component_type
                    ),
                ));
                continue;
            }
            let needs_binding = matches!(
                component.component_type.as_str(),
                "metric" | "progress" | "status"
            );
            match &component.value_binding {
                Some(binding) => {
                    if !self.data.iter().any(|d| &d.id == binding) {
                        errors.push(ValidationError::new(
                            format!("{path}.valueBinding"),
                            format!(
                                "binding {binding:?} does not reference a declared data source"
                            ),
                        ));
                    }
                }
                None if needs_binding => errors.push(ValidationError::new(
                    format!("{path}.valueBinding"),
                    format!(
                        "{} components require a valueBinding",
                        component.component_type
                    ),
                )),
                None => {}
            }
            if component.component_type == "metric"
                && component.label.as_deref().unwrap_or("").trim().is_empty()
            {
                errors.push(ValidationError::new(
                    format!("{path}.label"),
                    "metric components require a label",
                ));
            }
            if let Some(format) = &component.format {
                if !FORMATS.contains(&format.as_str()) {
                    errors.push(ValidationError::new(
                        format!("{path}.format"),
                        format!("must be one of {FORMATS:?}"),
                    ));
                }
            }
            if let Some(role) = &component.color_role {
                if !COLOR_ROLES.contains(&role.as_str()) {
                    errors.push(ValidationError::new(
                        format!("{path}.colorRole"),
                        format!("color must be a token role {COLOR_ROLES:?}, not {role:?}; raw hex values are not allowed"),
                    ));
                }
            }
            if let Some(asset) = &component.asset {
                if !is_safe_relative_path(asset) {
                    errors.push(ValidationError::new(
                        format!("{path}.asset"),
                        "asset must be a project-relative path without traversal",
                    ));
                }
            }
        }
        let mut setting_keys: Vec<&str> = Vec::new();
        for (i, setting) in self.settings.iter().enumerate() {
            let path = format!("settings[{i}]");
            if setting_keys.contains(&setting.key.as_str()) {
                errors.push(ValidationError::new(
                    format!("{path}.key"),
                    format!("duplicate setting key {:?}", setting.key),
                ));
            }
            setting_keys.push(&setting.key);
            if !["string", "boolean", "number", "select"].contains(&setting.setting_type.as_str()) {
                errors.push(ValidationError::new(
                    format!("{path}.type"),
                    "must be string, boolean, number or select",
                ));
            }
            if setting.setting_type == "select" && setting.options.is_empty() {
                errors.push(ValidationError::new(
                    format!("{path}.options"),
                    "select settings require options",
                ));
            }
            if setting.label.trim().is_empty() {
                errors.push(ValidationError::new(format!("{path}.label"), "required"));
            }
        }
        if let Some(layer) = &self.layer {
            if !WIDGET_ANCHORS.contains(&layer.anchor.as_str()) {
                errors.push(ValidationError::new(
                    "layer.anchor",
                    format!("must be one of {WIDGET_ANCHORS:?}"),
                ));
            }
            if !WIDGET_LAYERS.contains(&layer.layer.as_str()) {
                errors.push(ValidationError::new(
                    "layer.layer",
                    "widgets live under the shell: only background or bottom",
                ));
            }
            if !(-4096..=4096).contains(&layer.offset_x)
                || !(-4096..=4096).contains(&layer.offset_y)
            {
                errors.push(ValidationError::new(
                    "layer.offset",
                    "offsets must be within ±4096 logical pixels",
                ));
            }
        }
        if let Ok(raw) = serde_json::to_value(self) {
            scan_secrets(&raw, "widget", &mut errors);
            scan_forbidden(&raw, "widget", &mut errors);
        }
        errors
    }
}

/// Canonical deterministic serialization (stable key order).
pub fn canonical_widget_json(descriptor: &WidgetDescriptor) -> String {
    let mut text = serde_json::to_string_pretty(descriptor).expect("descriptor serializes");
    text.push('\n');
    text
}

/// Directory slug from the last id segment, e.g.
/// `org.example.system-monitor` -> `system-monitor`.
pub fn widget_slug(id: &str) -> String {
    id.rsplit('.').next().unwrap_or(id).to_string()
}

/// Universal widget export plan (ADR-004): the canonical descriptor
/// under `widgets/<slug>/widget.json` plus the export manifest.
/// Planning never writes and never executes anything.
pub fn plan_widget_export(
    descriptor: &WidgetDescriptor,
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let issues = descriptor.validate();
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    if dest_dir.exists() && !dest_dir.is_dir() {
        return Err(ProjectError::new(
            "EXPORT_DEST_INVALID",
            format!("{} exists and is not a directory", dest_dir.display()),
        ));
    }
    let relative = format!("widgets/{}/widget.json", widget_slug(&descriptor.id));
    let content = canonical_widget_json(descriptor);
    let hash = content_hash(&content);
    // Reuse the adapter manifest shape with a synthetic manifest view:
    // identity fields come from the descriptor itself.
    let manifest_content = {
        let value = serde_json::json!({
            "format": crate::theme_engine::EXPORT_FORMAT,
            "formatVersion": crate::theme_engine::EXPORT_FORMAT_VERSION,
            "adapter": { "id": "scarlix.universal", "version": crate::VERSION },
            "widget": {
                "id": descriptor.id,
                "name": descriptor.name,
                "version": descriptor.version,
            },
            "widgetSchemaVersion": descriptor.schema_version,
            "requiredPermissions": descriptor.required_permissions(),
            "files": [{ "path": relative, "sha256": hash }],
        });
        let mut text = serde_json::to_string_pretty(&value).expect("manifest serializes");
        text.push('\n');
        text
    };
    let _ = adapter_export_manifest_json; // shared helper kept for adapters
    let mut warnings = Vec::new();
    let files = vec![
        plan_file(dest_dir, &relative, content, None, &mut warnings)?,
        plan_file(
            dest_dir,
            EXPORT_MANIFEST_FILE,
            manifest_content,
            None,
            &mut warnings,
        )?,
    ];
    if files.iter().any(|f| f.action == "replace") {
        warnings.push(
            "existing files at the destination would be replaced; \
             explicit approval is required to apply"
                .into(),
        );
    }
    Ok(ExportPlan {
        adapter_id: "scarlix.universal".to_string(),
        adapter_version: crate::VERSION.to_string(),
        project_id: descriptor.id.clone(),
        project_name: descriptor.name.clone(),
        project_version: descriptor.version.clone(),
        format_version: descriptor.schema_version.clone(),
        dest_dir: dest_dir.display().to_string(),
        files,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> WidgetDescriptor {
        WidgetDescriptor::from_json(include_str!(
            "../../../examples/widgets/system-monitor/widget.json"
        ))
        .unwrap()
    }

    #[test]
    fn sample_widget_is_valid() {
        let widget = sample();
        assert_eq!(widget.validate(), vec![]);
        assert_eq!(widget.required_permissions(), vec!["system.metrics.read"]);
    }

    #[test]
    fn unknown_provider_and_wrong_permission_rejected() {
        let mut w = sample();
        w.data[0].id = "shell.output".into();
        w.presentation.components[0].value_binding = Some("shell.output".into());
        w.presentation.components[1].value_binding = Some("shell.output".into());
        assert!(w
            .validate()
            .iter()
            .any(|e| e.message.contains("allowlisted")));
        let mut w = sample();
        w.data[0].permission = "network.http".into();
        assert!(w
            .validate()
            .iter()
            .any(|e| e.message.contains("requires permission")));
    }

    #[test]
    fn dangling_binding_and_bad_refresh_rejected() {
        let mut w = sample();
        w.presentation.components[0].value_binding = Some("gpu.usage".into());
        w.refresh.default_interval_ms = 500;
        let errors = w.validate();
        assert!(errors
            .iter()
            .any(|e| e.message.contains("does not reference")));
        assert!(errors.iter().any(|e| e.path == "refresh.defaultIntervalMs"));
    }

    #[test]
    fn command_execution_keys_rejected() {
        let mut w = sample();
        w.targets
            .insert("evil".into(), serde_json::json!({"command": "rm -rf /"}));
        assert!(w
            .validate()
            .iter()
            .any(|e| e.message.contains("arbitrary command execution")));
    }

    #[test]
    fn universal_export_plan_and_apply() {
        use crate::theme_engine::apply_export_plan;
        let dir =
            std::env::temp_dir().join(format!("scarlix-widget-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let plan = plan_widget_export(&sample(), &dir).unwrap();
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == "widgets/system-monitor/widget.json"));
        assert!(!dir.exists(), "planning must not write");
        let report = apply_export_plan(&plan, false, &|_| Ok(())).unwrap();
        assert_eq!(report.written.len(), 2);
        let exported =
            std::fs::read_to_string(dir.join("widgets/system-monitor/widget.json")).unwrap();
        assert_eq!(exported, canonical_widget_json(&sample()));
        // Re-plan is unchanged; altered descriptor needs approval.
        let plan2 = plan_widget_export(&sample(), &dir).unwrap();
        assert!(plan2.files.iter().all(|f| f.action == "unchanged"));
        let mut changed = sample();
        changed.name = "Renamed".into();
        let plan3 = plan_widget_export(&changed, &dir).unwrap();
        assert_eq!(
            apply_export_plan(&plan3, false, &|_| Ok(()))
                .unwrap_err()
                .code,
            "EXPORT_OVERWRITE_NOT_APPROVED"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
