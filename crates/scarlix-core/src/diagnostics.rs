//! Diagnostic CLI core (Starship-inspired, own code).
//!
//! `doctor` reports environment, adapters and managed-path health;
//! `timings` measures the expensive core operations so "why is it
//! slow" has numbers; `explain` describes elements and commands in
//! plain language; `print-config` shows the effective configuration
//! (defaults + environment) and `commands` is the machine-readable
//! catalogue for scripts and AI agents. Everything here is
//! read-only and serialises to JSON.

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::Serialize;

use crate::builtin_preset::builtin_presets;
use crate::live_preview::{default_preview_dir, live_preview_status, LivePreviewStatus};
use crate::palette::{generate_from_offline, PaletteMode};
use crate::rice::{rice_from_template, rice_templates};
use crate::theme::ThemeTokens;
use crate::transaction::{doctor, DoctorReport};
use crate::wasm_sandbox::{run_wasm_plugin, WasmLimits, TEST_PLUGIN_WAT};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterDiagnostic {
    pub id: String,
    pub name: String,
    pub version: String,
    pub detected_version: Option<String>,
    pub tested_versions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticFinding {
    pub id: String,
    /// `ok`, `warn` or `info`.
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorDiagnostics {
    pub app_version: String,
    pub core_version: String,
    pub os: String,
    pub arch: String,
    pub session_type: Option<String>,
    pub current_desktop: Option<String>,
    pub wayland_display: Option<String>,
    pub adapters: Vec<AdapterDiagnostic>,
    pub findings: Vec<DiagnosticFinding>,
    pub live_preview: LivePreviewStatus,
    pub managed: Option<DoctorReport>,
}

fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

pub fn doctor_diagnostics(
    adapters: Vec<AdapterDiagnostic>,
    managed_dest: Option<&Path>,
) -> DoctorDiagnostics {
    let mut findings = Vec::new();
    let session_type = env_var("XDG_SESSION_TYPE");
    findings.push(DiagnosticFinding {
        id: "session".into(),
        status: if session_type.as_deref() == Some("wayland") {
            "ok".into()
        } else {
            "warn".into()
        },
        detail: match &session_type {
            Some(kind) => format!("session type {kind}"),
            None => "XDG_SESSION_TYPE is not set (headless or SSH session?)".into(),
        },
    });
    findings.push(DiagnosticFinding {
        id: "wayland-display".into(),
        status: if env_var("WAYLAND_DISPLAY").is_some() {
            "ok".into()
        } else {
            "warn".into()
        },
        detail: match env_var("WAYLAND_DISPLAY") {
            Some(display) => format!("WAYLAND_DISPLAY={display}"),
            None => "WAYLAND_DISPLAY is not set; GUI and live shell checks need a session".into(),
        },
    });
    for adapter in &adapters {
        findings.push(DiagnosticFinding {
            id: format!("adapter:{}", adapter.id),
            status: if adapter.detected_version.is_some() {
                "ok".into()
            } else {
                "info".into()
            },
            detail: match &adapter.detected_version {
                Some(version) => format!(
                    "{} {version} detected (adapter {}, tested: {})",
                    adapter.name,
                    adapter.version,
                    if adapter.tested_versions.is_empty() {
                        "none claimed".to_string()
                    } else {
                        adapter.tested_versions.join(", ")
                    }
                ),
                None => format!("{} not detected on this machine", adapter.name),
            },
        });
    }
    let preview = live_preview_status(&default_preview_dir());
    findings.push(DiagnosticFinding {
        id: "live-preview".into(),
        status: "info".into(),
        detail: if preview.active {
            format!(
                "live preview active at revision {:?} ({})",
                preview.revision,
                preview.label.as_deref().unwrap_or("")
            )
        } else {
            "no live preview active".into()
        },
    });
    DoctorDiagnostics {
        app_version: crate::VERSION.into(),
        core_version: crate::VERSION.into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        session_type,
        current_desktop: env_var("XDG_CURRENT_DESKTOP"),
        wayland_display: env_var("WAYLAND_DISPLAY"),
        adapters,
        findings,
        live_preview: preview,
        managed: managed_dest.map(doctor),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimingEntry {
    pub id: String,
    pub label: String,
    pub iterations: u32,
    pub total_micros: u128,
    pub average_micros: u128,
}

fn base_tokens() -> ThemeTokens {
    ThemeTokens::from_json(include_str!(
        "../../../examples/themes/midnight/theme/tokens.json"
    ))
    .expect("embedded midnight tokens are valid")
}

fn measure(id: &str, label: &str, iterations: u32, mut work: impl FnMut()) -> TimingEntry {
    let start = Instant::now();
    for _ in 0..iterations {
        work();
    }
    let total = start.elapsed().as_micros();
    TimingEntry {
        id: id.into(),
        label: label.into(),
        iterations,
        total_micros: total,
        average_micros: total / u128::from(iterations.max(1)),
    }
}

/// Measure the operations users feel: palette generation, rice
/// template build + validation, preset catalogue, WASM plugin run.
pub fn timings() -> Vec<TimingEntry> {
    let tokens = base_tokens();
    vec![
        measure("palette-offline", "Offline palette generation", 20, || {
            let _ = generate_from_offline(&tokens, "violet-night", PaletteMode::Midnight);
        }),
        measure(
            "rice-template",
            "Rice template build + validate",
            20,
            || {
                if let Ok(rice) = rice_from_template("cozy-top", "Timing", tokens.clone()) {
                    let _ = rice.validate();
                }
            },
        ),
        measure("preset-catalogue", "Built-in preset catalogue", 50, || {
            let _ = builtin_presets();
        }),
        measure("rice-templates", "Rice template list", 50, || {
            let _ = rice_templates();
        }),
        measure(
            "wasm-test-plugin",
            "WASM sandbox test plugin run",
            10,
            || {
                let _ = run_wasm_plugin(
                    "org.scarlix.timing",
                    TEST_PLUGIN_WAT.as_bytes(),
                    &[],
                    WasmLimits::default(),
                    0,
                );
            },
        ),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainEntry {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub details: String,
    /// True when the described action writes files.
    pub mutating: bool,
}

pub fn explain_catalogue() -> Vec<ExplainEntry> {
    let entry =
        |id: &str, title: &str, summary: &str, details: &str, mutating: bool| ExplainEntry {
            id: id.into(),
            title: title.into(),
            summary: summary.into(),
            details: details.into(),
            mutating,
        };
    vec![
        entry("doctor", "Doctor", "Environment and adapter health report.",
            "Read-only. Shows session, Wayland display, detected adapter versions and, with a destination, managed-path health.", false),
        entry("timings", "Timings", "How long core operations take.",
            "Read-only measurements of palette generation, rice validation, preset catalogue and the WASM sandbox, in microseconds.", false),
        entry("explain", "Explain", "What an element or command means.",
            "Plain-language catalogue; with a topic argument it prints one entry.", false),
        entry("print-config", "Print config", "Effective configuration.",
            "Defaults merged with environment overrides (XDG paths, preview channel, sandbox limits). Read-only.", false),
        entry("commands", "Command catalogue", "Machine-readable command list for scripts and AI agents.",
            "JSON with arguments, mutating flag and risk note per command. Read-only.", false),
        entry("preset", "Preset", "Apply a built-in preset in one command.",
            "Writes a rice project directory transactionally; refuses to overwrite without --force; undo restores the previous files. Never touches live desktop configuration.", true),
        entry("preset-list", "Preset list", "List built-in presets.", "Read-only catalogue of template and palette presets.", false),
        entry("live-preview", "Live preview", "Publish draft theme/rice to the preview channel.",
            "Writes preview.json in the state channel a running shell can watch; revert restores the previous payload. Live target configuration is not edited.", true),
        entry("wasm", "WASM sandbox", "Run a plugin in the sandbox.",
            "wasmi interpreter with fuel and memory limits; no filesystem or network imports; metrics only with the declared permission.", true),
        entry("undo", "Undo", "Reverse the last transactional apply in a destination.",
            "Refuses when a touched file changed since the apply, so newer edits are never discarded.", true),
    ]
}

pub fn explain(topic: Option<&str>) -> Vec<ExplainEntry> {
    let catalogue = explain_catalogue();
    match topic {
        None => catalogue,
        Some(topic) => catalogue.into_iter().filter(|e| e.id == topic).collect(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandCatalogueEntry {
    pub id: String,
    pub usage: String,
    pub summary: String,
    pub mutating: bool,
    pub risk: String,
}

pub fn command_catalogue() -> Vec<CommandCatalogueEntry> {
    let entry =
        |id: &str, usage: &str, summary: &str, mutating: bool, risk: &str| CommandCatalogueEntry {
            id: id.into(),
            usage: usage.into(),
            summary: summary.into(),
            mutating,
            risk: risk.into(),
        };
    vec![
        entry(
            "doctor",
            "scarlix-studio doctor [--dest <dir>] [--json]",
            "Environment, adapters, managed health",
            false,
            "read-only",
        ),
        entry(
            "timings",
            "scarlix-studio timings [--json]",
            "Core operation timings",
            false,
            "read-only",
        ),
        entry(
            "explain",
            "scarlix-studio explain [topic] [--json]",
            "Explain an element or command",
            false,
            "read-only",
        ),
        entry(
            "print-config",
            "scarlix-studio print-config [--json]",
            "Effective configuration",
            false,
            "read-only",
        ),
        entry(
            "commands",
            "scarlix-studio commands --json",
            "This catalogue",
            false,
            "read-only",
        ),
        entry(
            "preset-list",
            "scarlix-studio preset --list [--json]",
            "List built-in presets",
            false,
            "read-only",
        ),
        entry(
            "preset",
            "scarlix-studio preset <id> -o <dir> [--force] [--json]",
            "Apply a built-in preset",
            true,
            "writes the destination directory transactionally; refuses overwrite without --force",
        ),
        entry(
            "live-preview-status",
            "scarlix-studio live-preview status [--json]",
            "Preview channel status",
            false,
            "read-only",
        ),
        entry(
            "live-preview-revert",
            "scarlix-studio live-preview revert [--json]",
            "Revert the preview session",
            true,
            "restores or removes preview.json in the state channel",
        ),
        entry(
            "wasm-test",
            "scarlix-studio wasm test [--json]",
            "Run the built-in sandbox test plugin",
            true,
            "executes the embedded test module inside the sandbox limits",
        ),
        entry(
            "undo",
            "scarlix-studio undo <dir> [--json]",
            "Undo last apply in a destination",
            true,
            "restores backed-up files; refuses on conflict",
        ),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveConfig {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub config_home: String,
    pub state_home: String,
    pub preview_channel_dir: String,
    pub wasm_limits: WasmLimits,
    pub builtin_presets: Vec<String>,
    pub adapters: Vec<AdapterDiagnostic>,
}

fn xdg_dir(var: &str, fallback: &str) -> PathBuf {
    if let Some(value) = env_var(var) {
        return PathBuf::from(value);
    }
    let home = env_var("HOME").unwrap_or_else(|| ".".into());
    PathBuf::from(home).join(fallback)
}

pub fn print_config(adapters: Vec<AdapterDiagnostic>) -> EffectiveConfig {
    EffectiveConfig {
        app_version: crate::VERSION.into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        config_home: xdg_dir("XDG_CONFIG_HOME", ".config").display().to_string(),
        state_home: xdg_dir("XDG_STATE_HOME", ".local/state")
            .display()
            .to_string(),
        preview_channel_dir: default_preview_dir().display().to_string(),
        wasm_limits: WasmLimits::default(),
        builtin_presets: builtin_presets().iter().map(|p| p.id.clone()).collect(),
        adapters,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctor_reports_environment_and_adapters() {
        let report = doctor_diagnostics(
            vec![AdapterDiagnostic {
                id: "scarlix.niri".into(),
                name: "niri".into(),
                version: "1.0.0".into(),
                detected_version: Some("26.04".into()),
                tested_versions: vec!["26.04".into()],
            }],
            None,
        );
        assert_eq!(report.adapters.len(), 1);
        assert!(report.findings.iter().any(|f| f.id == "session"));
        assert!(serde_json::to_string(&report).is_ok());
    }

    #[test]
    fn timings_cover_core_operations() {
        let entries = timings();
        assert!(entries.len() >= 5);
        assert!(entries.iter().all(|e| e.iterations > 0));
    }

    #[test]
    fn explain_and_catalogue_are_consistent() {
        assert_eq!(explain(Some("preset")).len(), 1);
        assert!(explain(Some("nope")).is_empty());
        let catalogue = command_catalogue();
        assert!(catalogue.iter().any(|c| c.id == "preset" && c.mutating));
        assert!(catalogue.iter().any(|c| c.id == "doctor" && !c.mutating));
    }

    #[test]
    fn print_config_has_presets_and_limits() {
        let config = print_config(Vec::new());
        assert!(!config.builtin_presets.is_empty());
        assert!(config.wasm_limits.fuel > 0);
    }
}
