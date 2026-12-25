//! Schema-driven adapter options (Milestone H2/H3).
//!
//! An adapter declares its user-facing options once, as data: typed
//! fields with groups, descriptions, defaults, ranges and choices.
//! Studio renders the editor form from this schema (search, "changed
//! only", diff, try-before-save) instead of hand-writing a form per
//! adapter, and the same schema validates values on the backend —
//! the UI is never the authority.
//!
//! The module also carries the H3 building blocks: provenance
//! headers / include wrappers for generated files (for targets that
//! rewrite their own config, Studio generates a wrapper it owns and
//! never edits the target's file), and a structural pre-validation
//! of rendered config text before any plan is applied. Adapters may
//! override rendered-config validation with a stricter, verified
//! checker; the default never claims more than it checks.

use std::collections::BTreeMap;

use scarlix_core::validate::ValidationError;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Value type of one option field. The editor renders a matching
/// control; validation enforces the same type on the backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OptionKind {
    Boolean,
    Number,
    Integer,
    Text,
    Color,
    Choice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionChoice {
    pub value: String,
    pub label: String,
}

/// One declared option. `path` is a dotted key (`palette.name`);
/// values travel as a flat JSON object keyed by path, which keeps
/// diffing and "changed only" trivial and deterministic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionField {
    pub path: String,
    pub group: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    pub kind: OptionKind,
    pub default: Value,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<OptionChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

impl OptionField {
    pub fn new(
        path: &str,
        group: &str,
        label: &str,
        description: &str,
        kind: OptionKind,
        default: Value,
    ) -> Self {
        Self {
            path: path.to_string(),
            group: group.to_string(),
            label: label.to_string(),
            description: description.to_string(),
            kind,
            default,
            required: false,
            min: None,
            max: None,
            step: None,
            choices: Vec::new(),
            unit: None,
        }
    }

    pub fn range(mut self, min: f64, max: f64, step: f64) -> Self {
        self.min = Some(min);
        self.max = Some(max);
        self.step = Some(step);
        self
    }

    pub fn choices(mut self, choices: &[(&str, &str)]) -> Self {
        self.choices = choices
            .iter()
            .map(|(value, label)| OptionChoice {
                value: value.to_string(),
                label: label.to_string(),
            })
            .collect();
        self
    }
}

/// The full option schema one adapter declares.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionSchema {
    pub adapter_id: String,
    /// Schema shape version, e.g. `1.0.0`.
    pub schema_version: String,
    pub title: String,
    pub fields: Vec<OptionField>,
}

fn is_hex_color(value: &str) -> bool {
    let hex = value.strip_prefix('#').unwrap_or("");
    (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

fn check_value(field: &OptionField, value: &Value) -> Option<String> {
    match field.kind {
        OptionKind::Boolean => {
            if !value.is_boolean() {
                return Some("must be a boolean".into());
            }
        }
        OptionKind::Number | OptionKind::Integer => {
            let Some(n) = value.as_f64() else {
                return Some("must be a number".into());
            };
            if field.kind == OptionKind::Integer && n.fract() != 0.0 {
                return Some("must be a whole number".into());
            }
            if let Some(min) = field.min {
                if n < min {
                    return Some(format!("must be at least {min}"));
                }
            }
            if let Some(max) = field.max {
                if n > max {
                    return Some(format!("must be at most {max}"));
                }
            }
        }
        OptionKind::Text => {
            if !value.is_string() {
                return Some("must be text".into());
            }
            if field.required && value.as_str().is_some_and(|s| s.trim().is_empty()) {
                return Some("is required".into());
            }
        }
        OptionKind::Color => match value.as_str() {
            Some(s) if is_hex_color(s) => {}
            _ => return Some("must be a #RRGGBB or #RRGGBBAA color".into()),
        },
        OptionKind::Choice => match value.as_str() {
            Some(s) if field.choices.iter().any(|c| c.value == s) => {}
            _ => {
                let allowed: Vec<&str> = field.choices.iter().map(|c| c.value.as_str()).collect();
                return Some(format!("must be one of: {}", allowed.join(", ")));
            }
        },
    }
    None
}

impl OptionSchema {
    /// The schema itself must be sane before Studio renders or
    /// validates against it: unique paths, defaults that satisfy
    /// their own field, ordered ranges, choices where required.
    pub fn validate_schema(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for field in &self.fields {
            if seen.contains(&field.path.as_str()) {
                errors.push(ValidationError::new(
                    field.path.clone(),
                    "duplicate option path in schema",
                ));
            }
            seen.push(&field.path);
            if field.path.is_empty()
                || !field
                    .path
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
            {
                errors.push(ValidationError::new(
                    field.path.clone(),
                    "option path must be dotted ASCII",
                ));
            }
            if let (Some(min), Some(max)) = (field.min, field.max) {
                if min > max {
                    errors.push(ValidationError::new(
                        field.path.clone(),
                        "min is greater than max",
                    ));
                }
            }
            if field.kind == OptionKind::Choice && field.choices.is_empty() {
                errors.push(ValidationError::new(
                    field.path.clone(),
                    "choice field declares no choices",
                ));
            }
            if let Some(problem) = check_value(field, &field.default) {
                errors.push(ValidationError::new(
                    field.path.clone(),
                    format!("default value {problem}"),
                ));
            }
        }
        errors
    }

    pub fn field(&self, path: &str) -> Option<&OptionField> {
        self.fields.iter().find(|f| f.path == path)
    }

    /// Default values as a flat path-keyed object.
    pub fn defaults(&self) -> Map<String, Value> {
        self.fields
            .iter()
            .map(|f| (f.path.clone(), f.default.clone()))
            .collect()
    }

    /// Validate user values against the schema. Unknown paths are
    /// rejected (a typo must not silently become a no-op), missing
    /// paths fall back to defaults unless the field is required.
    pub fn validate_values(&self, values: &Map<String, Value>) -> Vec<ValidationError> {
        let mut errors = self.validate_schema();
        for (path, value) in values {
            match self.field(path) {
                None => errors.push(ValidationError::new(
                    path.clone(),
                    "unknown option for this adapter",
                )),
                Some(field) => {
                    if let Some(problem) = check_value(field, value) {
                        errors.push(ValidationError::new(path.clone(), problem));
                    }
                }
            }
        }
        for field in &self.fields {
            if field.required && !values.contains_key(&field.path) {
                errors.push(ValidationError::new(field.path.clone(), "is required"));
            }
        }
        errors
    }

    /// Values merged over defaults, in schema order. Callers
    /// validate first; unknown keys are dropped here.
    pub fn effective_values(&self, values: &Map<String, Value>) -> Map<String, Value> {
        self.fields
            .iter()
            .map(|f| {
                (
                    f.path.clone(),
                    values
                        .get(&f.path)
                        .cloned()
                        .unwrap_or_else(|| f.default.clone()),
                )
            })
            .collect()
    }

    /// Only the fields whose effective value differs from the
    /// default — the editor's "changed only" view and the honest
    /// record of what the user actually chose.
    pub fn changed_values(&self, values: &Map<String, Value>) -> Vec<OptionDiff> {
        let effective = self.effective_values(values);
        self.fields
            .iter()
            .filter(|f| effective.get(&f.path) != Some(&f.default))
            .map(|f| OptionDiff {
                path: f.path.clone(),
                label: f.label.clone(),
                default: f.default.clone(),
                value: effective.get(&f.path).cloned().unwrap_or(Value::Null),
            })
            .collect()
    }
}

/// One changed option: default versus chosen value.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionDiff {
    pub path: String,
    pub label: String,
    pub default: Value,
    pub value: Value,
}

/// Diff two value sets against the schema (try-before-save preview:
/// what would change if these values were saved/applied).
pub fn diff_values(
    schema: &OptionSchema,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Vec<OptionDiff> {
    let before = schema.effective_values(before);
    let after = schema.effective_values(after);
    schema
        .fields
        .iter()
        .filter(|f| before.get(&f.path) != after.get(&f.path))
        .map(|f| OptionDiff {
            path: f.path.clone(),
            label: f.label.clone(),
            default: before.get(&f.path).cloned().unwrap_or(Value::Null),
            value: after.get(&f.path).cloned().unwrap_or(Value::Null),
        })
        .collect()
}

/// Deterministic JSON rendering of the effective values, with the
/// changed set recorded separately. This is the try-before-save
/// preview and the provenance record adapters embed in export
/// manifests; it contains no timestamps or absolute paths.
pub fn render_options_json(schema: &OptionSchema, values: &Map<String, Value>) -> String {
    let effective: BTreeMap<String, Value> = schema.effective_values(values).into_iter().collect();
    let changed: Vec<String> = schema
        .changed_values(values)
        .into_iter()
        .map(|d| d.path)
        .collect();
    let value = serde_json::json!({
        "adapterId": schema.adapter_id,
        "schemaVersion": schema.schema_version,
        "values": effective,
        "changed": changed,
    });
    let mut text = serde_json::to_string_pretty(&value).expect("options render serializes");
    text.push('\n');
    text
}

// --- H3: provenance, generated wrappers, rendered-config checks ---

/// Where a generated file came from. Recorded in the file header
/// (comment-capable formats) and/or the export manifest, so a human
/// opening the file later knows it is generated, by what, and that
/// hand edits will be overwritten by the next apply.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub generated_by: String,
    pub adapter_id: String,
    pub adapter_version: String,
    /// What it was generated from, e.g. a SUDP project id.
    pub source: String,
    #[serde(default)]
    pub note: String,
}

impl Provenance {
    pub fn studio(adapter_id: &str, adapter_version: &str, source: &str) -> Self {
        Self {
            generated_by: "ScarLiX Studio".into(),
            adapter_id: adapter_id.into(),
            adapter_version: adapter_version.into(),
            source: source.into(),
            note: "Generated file — hand edits are overwritten by the next apply; \
                   change the SUDP project in ScarLiX Studio instead."
                .into(),
        }
    }
}

/// Config text formats Studio knows how to header-check. The
/// comment prefix is part of the format claim: JSON has none, so
/// provenance for JSON lives in the sidecar export manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigFormat {
    Json,
    Toml,
    Luau,
    Text,
}

impl ConfigFormat {
    pub fn from_path(path: &str) -> Self {
        if path.ends_with(".json") {
            ConfigFormat::Json
        } else if path.ends_with(".toml") {
            ConfigFormat::Toml
        } else if path.ends_with(".luau") || path.ends_with(".lua") {
            ConfigFormat::Luau
        } else {
            ConfigFormat::Text
        }
    }

    fn comment_prefix(self) -> Option<&'static str> {
        match self {
            ConfigFormat::Toml => Some("#"),
            ConfigFormat::Luau => Some("--"),
            ConfigFormat::Json | ConfigFormat::Text => None,
        }
    }
}

/// Provenance header for a generated file, or `None` for formats
/// without comments (JSON/Text — use the export manifest instead).
pub fn provenance_header(format: ConfigFormat, provenance: &Provenance) -> Option<String> {
    let prefix = format.comment_prefix()?;
    // Comment fields are single-line sanitized: a newline in source
    // or note must not inject config lines (audit V12).
    let clean = |value: &str| -> String {
        value
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect()
    };
    let provenance = &Provenance {
        generated_by: clean(&provenance.generated_by),
        adapter_id: clean(&provenance.adapter_id),
        adapter_version: clean(&provenance.adapter_version),
        source: clean(&provenance.source),
        note: clean(&provenance.note),
    };
    let mut out = String::new();
    out.push_str(&format!(
        "{prefix} Generated by {}\n",
        provenance.generated_by
    ));
    out.push_str(&format!(
        "{prefix} Adapter: {} {}\n",
        provenance.adapter_id, provenance.adapter_version
    ));
    out.push_str(&format!("{prefix} Source: {}\n", provenance.source));
    if !provenance.note.is_empty() {
        out.push_str(&format!("{prefix} {}\n", provenance.note));
    }
    Some(out)
}

/// Prepend the provenance header to generated content when the
/// format supports comments; otherwise return content unchanged
/// (the caller records provenance in the export manifest).
pub fn wrap_generated(format: ConfigFormat, content: &str, provenance: &Provenance) -> String {
    match provenance_header(format, provenance) {
        Some(header) => format!("{header}\n{content}"),
        None => content.to_string(),
    }
}

/// A generated wrapper file for targets that rewrite their own
/// config: Studio owns this small file, the target's file is never
/// edited. The include line itself is supplied by the adapter,
/// which is responsible for having verified the target's include
/// syntax — the SDK never invents one.
pub fn include_wrapper(
    format: ConfigFormat,
    include_line: &str,
    provenance: &Provenance,
) -> String {
    let header = provenance_header(format, provenance).unwrap_or_default();
    format!("{header}\n{}\n", include_line.trim_end())
}

/// Structural pre-validation of rendered config text before a plan
/// is applied. JSON is fully parsed. TOML gets an honest structural
/// check only (table headers / key = value lines, balanced quotes
/// and brackets) — it is not a TOML parser and does not claim to
/// be; adapters with a verified stricter checker override it.
/// Luau/Text are not checked here (plugin code is never executed,
/// and linting belongs to the target's own offline tools).
pub fn validate_rendered_config(
    format: ConfigFormat,
    path: &str,
    content: &str,
) -> Vec<ValidationError> {
    match format {
        ConfigFormat::Json => match serde_json::from_str::<Value>(content) {
            Ok(_) => Vec::new(),
            Err(e) => vec![ValidationError::new(
                path.to_string(),
                format!("rendered JSON does not parse: {e}"),
            )],
        },
        ConfigFormat::Toml => validate_toml_structure(path, content),
        ConfigFormat::Luau | ConfigFormat::Text => Vec::new(),
    }
}

fn validate_toml_structure(path: &str, content: &str) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    for (index, raw) in content.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line_no = index + 1;
        if line.starts_with('[') {
            if !line.ends_with(']') {
                errors.push(ValidationError::new(
                    path.to_string(),
                    format!("line {line_no}: table header does not end with ]"),
                ));
            }
            continue;
        }
        // Continuation lines of multi-line arrays/strings are
        // indented in every generator we emit; only top-level
        // statements must look like key = value.
        if raw.starts_with(char::is_whitespace) {
            continue;
        }
        if !line.contains('=') {
            errors.push(ValidationError::new(
                path.to_string(),
                format!("line {line_no}: expected key = value or [table]"),
            ));
            continue;
        }
        let quotes = line.matches('"').count();
        if quotes % 2 != 0 {
            errors.push(ValidationError::new(
                path.to_string(),
                format!("line {line_no}: unbalanced double quotes"),
            ));
        }
        let open = line.matches('[').count();
        let close = line.matches(']').count();
        if open != close {
            errors.push(ValidationError::new(
                path.to_string(),
                format!("line {line_no}: unbalanced [ ] brackets"),
            ));
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> OptionSchema {
        OptionSchema {
            adapter_id: "test.adapter".into(),
            schema_version: "1.0.0".into(),
            title: "Test options".into(),
            fields: vec![
                OptionField::new(
                    "palette.name",
                    "Palette",
                    "Palette name",
                    "Empty uses the project name.",
                    OptionKind::Text,
                    json!(""),
                ),
                OptionField::new(
                    "palette.terminal",
                    "Palette",
                    "Terminal colors",
                    "Include terminal colors.",
                    OptionKind::Boolean,
                    json!(true),
                ),
                OptionField::new(
                    "plugin.api",
                    "Plugin",
                    "Required API",
                    "Oldest required level.",
                    OptionKind::Integer,
                    json!(3),
                )
                .range(3.0, 63.0, 1.0),
                OptionField::new(
                    "palette.variant",
                    "Palette",
                    "Variant",
                    "Only dark is exported today.",
                    OptionKind::Choice,
                    json!("dark"),
                )
                .choices(&[("dark", "Dark")]),
                OptionField::new(
                    "accent",
                    "Palette",
                    "Accent",
                    "",
                    OptionKind::Color,
                    json!("#9B87FF"),
                ),
            ],
        }
    }

    fn values(pairs: &[(&str, Value)]) -> Map<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn schema_and_defaults_are_valid() {
        let s = schema();
        assert_eq!(s.validate_schema(), vec![]);
        assert_eq!(s.validate_values(&Map::new()), vec![]);
        assert_eq!(s.defaults()["plugin.api"], json!(3));
        assert!(s.changed_values(&Map::new()).is_empty());
    }

    #[test]
    fn invalid_values_rejected_per_field() {
        let s = schema();
        let bad = values(&[
            ("plugin.api", json!(999)),
            ("palette.variant", json!("light")),
            ("accent", json!("purple")),
            ("palette.terminal", json!("yes")),
            ("unknown.path", json!(1)),
        ]);
        let errors = s.validate_values(&bad);
        for path in [
            "plugin.api",
            "palette.variant",
            "accent",
            "palette.terminal",
            "unknown.path",
        ] {
            assert!(
                errors.iter().any(|e| e.path == path),
                "missing error for {path}: {errors:?}"
            );
        }
    }

    #[test]
    fn changed_only_and_diff() {
        let s = schema();
        let chosen = values(&[
            ("palette.terminal", json!(false)),
            ("plugin.api", json!(42)),
        ]);
        let changed = s.changed_values(&chosen);
        assert_eq!(changed.len(), 2);
        assert_eq!(changed[0].path, "palette.terminal");
        let diff = diff_values(&s, &Map::new(), &chosen);
        assert_eq!(diff.len(), 2);
        assert_eq!(diff[1].default, json!(3));
        assert_eq!(diff[1].value, json!(42));
        let rendered = render_options_json(&s, &chosen);
        assert!(rendered.contains("\"changed\""));
        assert!(rendered.contains("plugin.api"));
    }

    #[test]
    fn broken_schema_is_reported() {
        let mut s = schema();
        s.fields.push(s.fields[0].clone());
        s.fields[2].default = json!(999);
        let errors = s.validate_schema();
        assert!(errors.iter().any(|e| e.message.contains("duplicate")));
        assert!(errors.iter().any(|e| e.message.contains("default")));
    }

    #[test]
    fn provenance_header_and_wrapper() {
        let p = Provenance::studio("scarlix.noctalia", "0.1.0", "org.example.theme");
        let toml = wrap_generated(ConfigFormat::Toml, "id = \"a/b\"\n", &p);
        assert!(toml.starts_with("# Generated by ScarLiX Studio"));
        assert!(toml.contains("id = \"a/b\""));
        // JSON has no comments: content unchanged, manifest carries it.
        let json_text = wrap_generated(ConfigFormat::Json, "{}\n", &p);
        assert_eq!(json_text, "{}\n");
        let wrapper = include_wrapper(ConfigFormat::Toml, "include = \"x.toml\"", &p);
        assert!(wrapper.contains("# Adapter: scarlix.noctalia 0.1.0"));
        assert!(wrapper.trim_end().ends_with("include = \"x.toml\""));
    }

    #[test]
    fn rendered_config_validation() {
        assert!(validate_rendered_config(ConfigFormat::Json, "a.json", "{\"a\":1}").is_empty());
        assert_eq!(
            validate_rendered_config(ConfigFormat::Json, "a.json", "{nope").len(),
            1
        );
        let good = "# comment\nid = \"a/b\"\nplugin_api = 3\n\n[[widget]]\n  key = \"label\"\n";
        assert!(validate_rendered_config(ConfigFormat::Toml, "plugin.toml", good).is_empty());
        let bad = "id \"a/b\"\nname = \"unterminated\n[table\n";
        assert_eq!(
            validate_rendered_config(ConfigFormat::Toml, "plugin.toml", bad).len(),
            3
        );
        assert_eq!(ConfigFormat::from_path("x/plugin.toml"), ConfigFormat::Toml);
        assert_eq!(
            ConfigFormat::from_path("x/palette.json"),
            ConfigFormat::Json
        );
    }
}
