//! Widget layer under the shell (Milestone M2).
//!
//! Logic is separated from rendering: [`evaluate_widget`] is a pure
//! function from (descriptor, provider values, theme tokens) to a
//! render model. A renderer (Studio preview today, an adapter
//! tomorrow) only draws the model; it never decides values, formats
//! or colors. Colors travel as token *roles* and are resolved
//! against the current theme at evaluation time, so a theme change
//! recolors widgets without touching the descriptor — the
//! [`ThemeWatch`] model detects that change by content hash.
//!
//! The gallery is a set of built-in templates from real demand
//! (clock, system monitor, battery, media, weather, note). Templates
//! are ordinary descriptors: they validate through the same rules,
//! declare only allowlisted providers, and contain no code. Foreign
//! widget code is never executed (ADR-005); importing a widget means
//! importing its declarative descriptor or nothing.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::theme::ThemeTokens;
use crate::theme_engine::content_hash;
use crate::widget::{WidgetComponent, WidgetDescriptor, WidgetLayer};

/// One gallery template: a ready descriptor plus gallery metadata.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Estimated refresh cost class: `light`, `moderate`, `heavy`.
    pub perf_class: String,
    pub descriptor: WidgetDescriptor,
}

fn component(
    component_type: &str,
    label: Option<&str>,
    binding: Option<&str>,
    format: Option<&str>,
    color_role: Option<&str>,
) -> WidgetComponent {
    WidgetComponent {
        component_type: component_type.into(),
        label: label.map(str::to_string),
        value_binding: binding.map(str::to_string),
        format: format.map(str::to_string),
        asset: None,
        color_role: color_role.map(str::to_string),
    }
}

#[allow(clippy::too_many_arguments)]
fn descriptor(
    slug: &str,
    name: &str,
    description: &str,
    refresh_ms: u64,
    data: Vec<(&str, &str, Option<&str>, &str)>,
    layout: &str,
    components: Vec<WidgetComponent>,
    anchor: &str,
) -> WidgetDescriptor {
    WidgetDescriptor {
        schema_version: "1.0.0".into(),
        id: format!("org.scarlix.widgets.{slug}"),
        name: name.into(),
        version: "1.0.0".into(),
        author: Some("ScarLiX Studio".into()),
        description: Some(description.into()),
        refresh: crate::widget::RefreshPolicy {
            minimum_interval_ms: refresh_ms.clamp(100, 1000),
            default_interval_ms: refresh_ms,
        },
        data: data
            .into_iter()
            .map(
                |(id, value_type, unit, permission)| crate::widget::DataSource {
                    id: id.into(),
                    value_type: value_type.into(),
                    unit: unit.map(str::to_string),
                    permission: permission.into(),
                },
            )
            .collect(),
        presentation: crate::widget::Presentation {
            layout: layout.into(),
            components,
        },
        settings: Vec::new(),
        accessibility: Some(crate::widget::Accessibility {
            label: Some(name.into()),
            description: Some(description.into()),
        }),
        layer: Some(WidgetLayer {
            anchor: anchor.into(),
            offset_x: 24,
            offset_y: 24,
            layer: "bottom".into(),
            output: None,
        }),
        targets: BTreeMap::new(),
        extra: BTreeMap::new(),
    }
}

/// Refresh cost estimate: providers × frequency. Honest estimate,
/// not a measurement; the UI labels it as such.
pub fn perf_class(descriptor: &WidgetDescriptor) -> &'static str {
    let per_minute = 60_000u64 / descriptor.refresh.default_interval_ms.max(100);
    let cost = per_minute * descriptor.data.len() as u64;
    if cost <= 12 {
        "light"
    } else if cost <= 120 {
        "moderate"
    } else {
        "heavy"
    }
}

/// Built-in gallery. Every template validates clean (tested).
pub fn widget_templates() -> Vec<WidgetTemplate> {
    let metrics = "system.metrics.read";
    let raw = vec![
        descriptor(
            "clock",
            "Clock",
            "Large calm clock for the desktop layer.",
            30_000,
            vec![("clock.time", "string", Some("text"), metrics)],
            "vertical",
            vec![component(
                "text",
                Some("Time"),
                Some("clock.time"),
                Some("text"),
                Some("text"),
            )],
            "top-right",
        ),
        descriptor(
            "system-monitor",
            "System monitor",
            "CPU and memory at a glance, colored by token role.",
            2_000,
            vec![
                ("cpu.usage", "number", Some("percent"), metrics),
                ("memory.used", "number", Some("bytes"), metrics),
                ("memory.total", "number", Some("bytes"), metrics),
            ],
            "vertical",
            vec![
                component(
                    "metric",
                    Some("CPU"),
                    Some("cpu.usage"),
                    Some("percent"),
                    Some("primary"),
                ),
                component(
                    "progress",
                    Some("CPU load"),
                    Some("cpu.usage"),
                    Some("percent"),
                    Some("accent"),
                ),
                component(
                    "metric",
                    Some("Memory"),
                    Some("memory.used"),
                    Some("bytes"),
                    Some("secondary"),
                ),
            ],
            "top-left",
        ),
        descriptor(
            "battery",
            "Battery",
            "Charge level and charging state.",
            60_000,
            vec![
                ("battery.level", "number", Some("percent"), metrics),
                ("battery.charging", "boolean", None, metrics),
            ],
            "horizontal",
            vec![
                component(
                    "metric",
                    Some("Battery"),
                    Some("battery.level"),
                    Some("percent"),
                    Some("success"),
                ),
                component(
                    "status",
                    Some("Charging"),
                    Some("battery.charging"),
                    Some("text"),
                    Some("textMuted"),
                ),
            ],
            "bottom-right",
        ),
        descriptor(
            "now-playing",
            "Now playing",
            "Current track title and playback state.",
            5_000,
            vec![
                ("media.title", "string", Some("text"), metrics),
                ("media.playing", "boolean", None, metrics),
            ],
            "vertical",
            vec![
                component(
                    "text",
                    Some("Track"),
                    Some("media.title"),
                    Some("text"),
                    Some("text"),
                ),
                component(
                    "status",
                    Some("Playing"),
                    Some("media.playing"),
                    Some("text"),
                    Some("accent"),
                ),
            ],
            "bottom-left",
        ),
        descriptor(
            "weather",
            "Weather",
            "Temperature and condition (needs network permission).",
            900_000,
            vec![
                (
                    "weather.temperature",
                    "number",
                    Some("celsius"),
                    "network.http",
                ),
                ("weather.condition", "string", Some("text"), "network.http"),
            ],
            "vertical",
            vec![
                component(
                    "metric",
                    Some("Outside"),
                    Some("weather.temperature"),
                    Some("number"),
                    Some("secondary"),
                ),
                component(
                    "text",
                    Some("Condition"),
                    Some("weather.condition"),
                    Some("text"),
                    Some("textMuted"),
                ),
            ],
            "top-right",
        ),
        descriptor(
            "note",
            "Note",
            "A short custom text from the project.",
            3_600_000,
            vec![(
                "custom.text",
                "string",
                Some("text"),
                "filesystem.project.read",
            )],
            "vertical",
            vec![component(
                "text",
                Some("Note"),
                Some("custom.text"),
                Some("text"),
                Some("text"),
            )],
            "bottom-left",
        ),
    ];
    raw.into_iter()
        .map(|d| WidgetTemplate {
            id: d.id.clone(),
            name: d.name.clone(),
            description: d.description.clone().unwrap_or_default(),
            perf_class: perf_class(&d).to_string(),
            descriptor: d,
        })
        .collect()
}

/// One rendered component: everything a renderer needs, nothing it
/// must decide. `color` is resolved from the role against the theme;
/// `color_role` is kept so renderers can re-resolve on theme change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderedComponent {
    #[serde(rename = "type")]
    pub component_type: String,
    pub label: Option<String>,
    pub text: String,
    /// 0.0..=1.0 for progress components, when the value is numeric.
    pub progress: Option<f64>,
    pub color_role: Option<String>,
    pub color: Option<String>,
}

/// The render model: pure output of widget logic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderModel {
    pub widget_id: String,
    pub name: String,
    pub layout: String,
    pub anchor: Option<String>,
    pub layer: Option<String>,
    pub components: Vec<RenderedComponent>,
    /// Providers whose value was missing; rendered as an em dash,
    /// never invented.
    pub missing_providers: Vec<String>,
    /// Hash of the theme the colors were resolved against.
    pub theme_hash: String,
}

fn format_value(value: &serde_json::Value, format: Option<&str>) -> (String, Option<f64>) {
    match value {
        serde_json::Value::Number(n) => {
            let v = n.as_f64().unwrap_or(0.0);
            match format {
                Some("percent") => (format!("{v:.0}%"), Some((v / 100.0).clamp(0.0, 1.0))),
                Some("bytes") => (format_bytes(v), None),
                Some("duration") => (format!("{}:{:02}", (v as u64) / 60, (v as u64) % 60), None),
                _ => {
                    if v.fract() == 0.0 {
                        (format!("{v:.0}"), None)
                    } else {
                        (format!("{v:.1}"), None)
                    }
                }
            }
        }
        serde_json::Value::Bool(b) => (if *b { "on".into() } else { "off".into() }, None),
        serde_json::Value::String(s) => (s.clone(), None),
        _ => ("—".into(), None),
    }
}

fn format_bytes(v: f64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = v;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Evaluate widget logic into a render model. Pure: same inputs,
/// same model. Missing provider values render as "—" and are listed.
pub fn evaluate_widget(
    descriptor: &WidgetDescriptor,
    values: &BTreeMap<String, serde_json::Value>,
    tokens: &ThemeTokens,
) -> RenderModel {
    let theme_hash = content_hash(&crate::theme_engine::canonical_tokens_json(tokens));
    let mut missing = Vec::new();
    let components = descriptor
        .presentation
        .components
        .iter()
        .map(|c| {
            let (text, progress) = match &c.value_binding {
                Some(binding) => match values.get(binding) {
                    Some(value) => format_value(value, c.format.as_deref()),
                    None => {
                        if !missing.contains(binding) {
                            missing.push(binding.clone());
                        }
                        ("—".to_string(), None)
                    }
                },
                None => (c.label.clone().unwrap_or_default(), None),
            };
            RenderedComponent {
                component_type: c.component_type.clone(),
                label: c.label.clone(),
                text,
                progress,
                color_role: c.color_role.clone(),
                color: c
                    .color_role
                    .as_ref()
                    .and_then(|role| tokens.colors.get(role).cloned()),
            }
        })
        .collect();
    RenderModel {
        widget_id: descriptor.id.clone(),
        name: descriptor.name.clone(),
        layout: descriptor.presentation.layout.clone(),
        anchor: descriptor.layer.as_ref().map(|l| l.anchor.clone()),
        layer: descriptor.layer.as_ref().map(|l| l.layer.clone()),
        components,
        missing_providers: missing,
        theme_hash,
    }
}

/// Theme watching model: remembers the last theme hash and reports
/// when a re-render is needed. The host polls (file watch, IPC,
/// timer — host's choice); the decision logic lives here and is
/// testable without any watcher.
#[derive(Debug, Clone, Default)]
pub struct ThemeWatch {
    last_hash: Option<String>,
}

impl ThemeWatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` when the theme changed since the last poll
    /// (including the first poll), meaning widgets should re-render.
    pub fn poll(&mut self, tokens: &ThemeTokens) -> bool {
        let hash = content_hash(&crate::theme_engine::canonical_tokens_json(tokens));
        if self.last_hash.as_deref() == Some(hash.as_str()) {
            false
        } else {
            self.last_hash = Some(hash);
            true
        }
    }

    pub fn reset(&mut self) {
        self.last_hash = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap()
    }

    #[test]
    fn gallery_templates_all_validate() {
        let templates = widget_templates();
        assert_eq!(templates.len(), 6);
        for t in &templates {
            assert_eq!(t.descriptor.validate(), vec![], "{}", t.id);
            assert!(t.descriptor.layer.is_some());
            assert!(["light", "moderate", "heavy"].contains(&t.perf_class.as_str()));
        }
        // Weather is the only template needing network permission.
        let weather = templates
            .iter()
            .find(|t| t.id.ends_with("weather"))
            .unwrap();
        assert!(weather
            .descriptor
            .required_permissions()
            .contains(&"network.http".to_string()));
    }

    #[test]
    fn evaluate_resolves_roles_and_formats() {
        let monitor = widget_templates()
            .into_iter()
            .find(|t| t.id.ends_with("system-monitor"))
            .unwrap()
            .descriptor;
        let mut values = BTreeMap::new();
        values.insert("cpu.usage".into(), serde_json::json!(42.4));
        values.insert("memory.used".into(), serde_json::json!(8_589_934_592u64));
        let model = evaluate_widget(&monitor, &values, &tokens());
        assert_eq!(model.components[0].text, "42%");
        assert_eq!(model.components[0].color_role.as_deref(), Some("primary"));
        assert_eq!(
            model.components[0].color,
            tokens().colors.get("primary").cloned()
        );
        assert!((model.components[1].progress.unwrap() - 0.424).abs() < 0.001);
        assert_eq!(model.components[2].text, "8.0 GiB");
        assert!(model.missing_providers.is_empty());
        assert_eq!(model.anchor.as_deref(), Some("top-left"));
    }

    #[test]
    fn missing_values_are_dashes_not_inventions() {
        let clock = widget_templates()
            .into_iter()
            .find(|t| t.id.ends_with("clock"))
            .unwrap()
            .descriptor;
        let model = evaluate_widget(&clock, &BTreeMap::new(), &tokens());
        assert_eq!(model.components[0].text, "—");
        assert_eq!(model.missing_providers, vec!["clock.time"]);
    }

    #[test]
    fn raw_hex_color_role_is_rejected() {
        let mut clock = widget_templates()[0].descriptor.clone();
        clock.presentation.components[0].color_role = Some("#FF0000".into());
        assert!(clock
            .validate()
            .iter()
            .any(|e| e.path.contains("colorRole")));
        clock.presentation.components[0].color_role = Some("accent".into());
        clock.layer.as_mut().unwrap().layer = "overlay".into();
        assert!(clock.validate().iter().any(|e| e.path == "layer.layer"));
    }

    #[test]
    fn theme_watch_detects_change_once() {
        let mut watch = ThemeWatch::new();
        let base = tokens();
        assert!(watch.poll(&base), "first poll renders");
        assert!(!watch.poll(&base), "same theme, no re-render");
        let mut changed = base.clone();
        changed.colors.insert("primary".into(), "#FF0000".into());
        assert!(watch.poll(&changed));
        assert!(!watch.poll(&changed));
        watch.reset();
        assert!(watch.poll(&changed));
    }

    #[test]
    fn perf_class_scales_with_refresh() {
        let mut clock = widget_templates()[0].descriptor.clone();
        assert_eq!(perf_class(&clock), "light");
        clock.refresh.default_interval_ms = 100;
        assert_eq!(perf_class(&clock), "heavy");
    }
}
