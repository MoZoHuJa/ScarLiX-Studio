//! Built-in Caelestia adapter (Milestone L2, second shell adapter).
//!
//! Verified from the official `caelestia-dots/shell` README on
//! 2026-12-23 (see `docs/adapters/caelestia-verification.md`):
//!
//! - Configuration is a **sparse** `~/.config/caelestia/shell.json`:
//!   the file is not created by default, omitted options keep their
//!   defaults, and copying the full example config is explicitly
//!   discouraged upstream. This adapter therefore exports only the
//!   few keys it can map honestly.
//! - Per-monitor overrides live in
//!   `~/.config/caelestia/monitors/<monitor_name>/shell.json` and win
//!   over the global file (some options ignore per-monitor files;
//!   `bar.persistent` is the documented example that respects them).
//! - Start: `caelestia shell -d` (preferred) or `qs -c caelestia -n -d`;
//!   omitting `-d` keeps the shell attached, which is what Studio's
//!   exact-PID switching needs. IPC: `caelestia shell ...`, list via
//!   `caelestia shell -s`.
//! - Verified `shell.json` keys used here: `appearance.rounding.scale`,
//!   `appearance.spacing.scale`, `appearance.padding.scale`,
//!   `appearance.font.scale`, `appearance.font.clock`,
//!   `appearance.font.workspaces`, `bar.persistent`.
//!
//! Not verified, therefore not claimed: any installed version (the
//! shell is not installed on the development machine, so `tested` is
//! empty and support is `unknown`), static color keys (Caelestia's
//! scheme is dynamic from the wallpaper; no static palette keys were
//! verified, so theme colors are `unknown`, never invented), and IPC
//! action names beyond the documented `mpris getActive` example.
//!
//! Upstream is GPL-3.0. Studio's license is undecided, so this adapter
//! uses only the documented file format as a target — no upstream
//! code, assets or config content is copied. The adapter only plans
//! exports into a user-chosen directory (ADR-004).

pub mod rice_layout;

use std::path::Path;

use scarlix_adapter_sdk::capability::CapabilitySupport;
use scarlix_adapter_sdk::compatibility::{CompatibilityFinding, CompatibilityStatus};
use scarlix_adapter_sdk::manifest::{
    Entrypoint, FeatureSupport, InstallationSupport, ManifestCapabilities, TargetRef, TargetVersion,
};
use scarlix_adapter_sdk::{
    AdapterManifest, CapabilityReport, CompatibilityReport, DesktopAdapter, EnvironmentInfo,
    OptionField, OptionKind, OptionSchema, ProjectInput, Provenance,
};
use scarlix_core::shell::{
    ReadinessProbe, ShellAction, ShellActionBinding, ShellDescriptor, ShellRuntimeKind,
    StopStrategy,
};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::{ProjectError, ThemeTokens};

pub const ADAPTER_ID: &str = "scarlix.caelestia";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct CaelestiaAdapter;

fn clamp_scale(value: f64) -> f64 {
    // Scales are multipliers around the upstream default of 1 in the
    // example config; keep exports inside a sane, documented band.
    (value.clamp(0.5, 2.0) * 100.0).round() / 100.0
}

/// Sparse `shell.json` from SUDP tokens. Only verified keys, only when
/// the corresponding token exists — omitted means "upstream default",
/// which is exactly the sparse semantics upstream documents.
///
/// Scale mapping is an *adapted* approximation: SUDP spacing/radii are
/// logical pixels, Caelestia takes multipliers. The bases below are
/// Studio's documented choice, not an upstream claim.
pub fn shell_json(tokens: &ThemeTokens, bar_persistent: bool) -> String {
    let mut appearance = serde_json::Map::new();
    if let Some(radius) = tokens.shape.as_ref().and_then(|s| s.radius_medium) {
        appearance.insert(
            "rounding".into(),
            serde_json::json!({ "scale": clamp_scale(radius / 12.0) }),
        );
    }
    if let Some(md) = tokens.spacing.as_ref().and_then(|s| s.md) {
        appearance.insert(
            "spacing".into(),
            serde_json::json!({ "scale": clamp_scale(md / 12.0) }),
        );
    }
    if let Some(sm) = tokens.spacing.as_ref().and_then(|s| s.sm) {
        appearance.insert(
            "padding".into(),
            serde_json::json!({ "scale": clamp_scale(sm / 8.0) }),
        );
    }
    let mut font = serde_json::Map::new();
    if let Some(size) = tokens.typography.as_ref().and_then(|t| t.size_base) {
        font.insert("scale".into(), serde_json::json!(clamp_scale(size / 14.0)));
    }
    if let Some(family) = tokens
        .typography
        .as_ref()
        .and_then(|t| t.family.as_ref())
        .filter(|f| !f.trim().is_empty())
    {
        font.insert("clock".into(), serde_json::json!(family));
        font.insert("workspaces".into(), serde_json::json!(family));
    }
    if !font.is_empty() {
        appearance.insert("font".into(), serde_json::Value::Object(font));
    }
    let mut root = serde_json::Map::new();
    if !appearance.is_empty() {
        root.insert("appearance".into(), serde_json::Value::Object(appearance));
    }
    root.insert(
        "bar".into(),
        serde_json::json!({ "persistent": bar_persistent }),
    );
    let mut text =
        serde_json::to_string_pretty(&serde_json::Value::Object(root)).expect("shell.json");
    text.push('\n');
    text
}

/// Per-monitor override file: only `bar.persistent`, the documented
/// per-monitor example. Appearance options are global-only upstream
/// for several keys, so Studio does not put them here.
pub fn monitor_shell_json(bar_persistent: bool) -> String {
    let mut text = serde_json::to_string_pretty(&serde_json::json!({
        "bar": { "persistent": bar_persistent }
    }))
    .expect("monitor shell.json");
    text.push('\n');
    text
}

fn findings(tokens: Option<&ThemeTokens>) -> Vec<CompatibilityFinding> {
    use CompatibilityStatus::*;
    let mut out = vec![
        CompatibilityFinding::new(
            "caelestia.colors",
            "colors",
            Unknown,
            "Caelestia's color scheme is dynamic (derived from the wallpaper via its CLI); no static palette keys in shell.json were verified, so SUDP colors are not exported rather than guessed.",
        ),
        CompatibilityFinding::new(
            "caelestia.version",
            "target.version",
            Unknown,
            "No Caelestia version has been tested by Studio (not installed on the development machine); support is unknown until a version is verified on a real install.",
        ),
    ];
    if let Some(tokens) = tokens {
        if tokens
            .shape
            .as_ref()
            .and_then(|s| s.radius_medium)
            .is_some()
        {
            out.push(CompatibilityFinding::new(
                "caelestia.shape.radius",
                "shape.radiusMedium",
                Adapted,
                "Radius maps to appearance.rounding.scale as a multiplier (radiusMedium/12, clamped 0.5..2); exact pixel radii are not representable.",
            ));
        }
        if tokens.spacing.is_some() {
            out.push(CompatibilityFinding::new(
                "caelestia.spacing",
                "spacing",
                Adapted,
                "Spacing maps to appearance.spacing/padding scale multipliers; the per-step SUDP scale collapses to two multipliers.",
            ));
        }
        if tokens
            .typography
            .as_ref()
            .and_then(|t| t.family.as_ref())
            .is_some()
        {
            out.push(CompatibilityFinding::new(
                "caelestia.typography.family",
                "typography.family",
                Partial,
                "Family maps to appearance.font.clock/workspaces only; headline/title families keep upstream defaults.",
            ));
        }
        if tokens.effects.is_some() {
            out.push(CompatibilityFinding::new(
                "caelestia.effects",
                "effects",
                Unknown,
                "Opacity/blur keys exist upstream (appearance.transparency.*) but their value shape was not verified; not exported.",
            ));
        }
    } else {
        out.push(CompatibilityFinding::new(
            "caelestia.theme.missing",
            "theme",
            Unsupported,
            "Project has no theme tokens; there is nothing to export for Caelestia.",
        ));
    }
    out
}

pub fn option_schema() -> OptionSchema {
    OptionSchema {
        adapter_id: ADAPTER_ID.into(),
        schema_version: "1.0.0".into(),
        title: "Caelestia export options".into(),
        fields: vec![
            OptionField::new(
                "bar.persistent",
                "Bar",
                "Bar always visible",
                "bar.persistent in shell.json (verified key; false auto-hides the bar).",
                OptionKind::Boolean,
                serde_json::json!(true),
            ),
            OptionField::new(
                "monitor.name",
                "Per-monitor",
                "Monitor override",
                "When set (e.g. DP-1), also export monitors/<name>/shell.json with the bar setting, the documented per-monitor override. Empty exports only the global file.",
                OptionKind::Text,
                serde_json::json!(""),
            ),
            OptionField::new(
                "monitor.barPersistent",
                "Per-monitor",
                "Bar always visible on that monitor",
                "bar.persistent inside the per-monitor override file.",
                OptionKind::Boolean,
                serde_json::json!(false),
            ),
        ],
    }
}

/// Shell-switching descriptor (L1). Start command and IPC surface are
/// verified from the official README; individual action names are
/// not (only `mpris getActive` is documented), so bindings stay
/// unknown and unexecutable until verified on a real install.
pub fn shell_descriptor() -> ShellDescriptor {
    let unknown = |action: ShellAction| {
        ShellActionBinding::unknown(
            action,
            "IPC exists (caelestia shell ..., list with caelestia shell -s) but this action name is not verified from official docs",
        )
    };
    ShellDescriptor {
        id: "caelestia".into(),
        name: "Caelestia".into(),
        adapter_id: ADAPTER_ID.into(),
        runtime: ShellRuntimeKind::QuickshellConfig,
        // Without -d the shell stays attached (README), so the exact
        // spawned PID is the shell Studio may later stop.
        start_argv: vec!["caelestia".into(), "shell".into()],
        stop: StopStrategy::SignalExactPid,
        readiness: ReadinessProbe::ProcessAlive,
        actions: ShellAction::all().iter().map(|a| unknown(*a)).collect(),
        compositors: vec!["hyprland".into()],
        notes: "Quickshell shell for Hyprland. No version tested by Studio yet; sparse shell.json export only, colors stay dynamic upstream.".into(),
    }
}

fn binary_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

impl DesktopAdapter for CaelestiaAdapter {
    fn manifest(&self) -> AdapterManifest {
        AdapterManifest {
            manifest_version: "1.0.0".into(),
            id: ADAPTER_ID.into(),
            name: "Caelestia Adapter".into(),
            version: ADAPTER_VERSION.into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            description:
                "Exports a sparse Caelestia shell.json (verified keys only) plus an optional per-monitor override. No version tested yet; colors are dynamic upstream and not exported."
                    .into(),
            license: "LicenseRef-Proprietary".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "caelestia".into(),
            },
            capabilities: ManifestCapabilities {
                environment_detection: true,
                theme: FeatureSupport {
                    validate: true,
                    export: true,
                    preview: false,
                },
                widget: FeatureSupport::default(),
                plugin: FeatureSupport::default(),
                installation: InstallationSupport {
                    plan: true,
                    apply: false,
                    uninstall_plan: true,
                },
            },
            targets: vec![TargetRef {
                id: "caelestia".into(),
                version: TargetVersion {
                    minimum: None,
                    maximum: None,
                    // Honest: nothing tested yet.
                    tested: vec![],
                },
            }],
            permissions: vec![
                "desktop.target.detect".into(),
                "filesystem.export.write".into(),
            ],
        }
    }

    fn detect_environment(&self) -> EnvironmentInfo {
        // Read-only: PATH presence only. No version flag is verified
        // upstream, so no version is guessed and no config is read.
        let installed = binary_in_path("caelestia");
        EnvironmentInfo {
            adapter_id: ADAPTER_ID.into(),
            target_id: "caelestia".into(),
            installed: Some(installed),
            version: None,
            version_tested: false,
            support_status: if installed { "unknown" } else { "not-installed" }.into(),
            warning: Some(
                "No Caelestia version is tested by Studio yet; exports use only documented shell.json keys and must be checked on a real install."
                    .into(),
            ),
            details: vec![if installed {
                "caelestia binary found in PATH (version not verified)".into()
            } else {
                "caelestia binary not found in PATH".into()
            }],
        }
    }

    fn option_schema(&self) -> Option<OptionSchema> {
        Some(option_schema())
    }

    fn shell_descriptor(&self) -> Option<ShellDescriptor> {
        Some(shell_descriptor())
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new("theme.colors", Unknown, Some("Scheme is dynamic from the wallpaper upstream; no static palette keys verified, colors are not exported.")),
                CapabilitySupport::new("theme.variant", Unknown, Some("Light/dark follows the dynamic scheme upstream; no verified shell.json switch exported.")),
                CapabilitySupport::new("theme.typography", Partial, Some("Family maps to font.clock/workspaces and size to font.scale; headline/title keep defaults.")),
                CapabilitySupport::new("theme.spacing", Adapted, Some("Spacing/radius/padding collapse to verified scale multipliers.")),
                CapabilitySupport::new("theme.opacity", Unknown, Some("appearance.transparency.* exists upstream but its value shape is unverified.")),
                CapabilitySupport::new("theme.blur", Unknown, Some("No verified blur key in shell.json documentation read so far.")),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens.")),
                CapabilitySupport::new("widget.static", Unknown, Some("Caelestia widget/plugin format not verified; nothing generated.")),
                CapabilitySupport::new("plugin.lifecycle", Unknown, Some("No verified plugin format; Studio generates and installs nothing.")),
                CapabilitySupport::new("rice.bar-layout", Partial, Some("Bar entries/statusIcons/persistence render from verified example-config ids (Milestone R); position/form/thickness have no verified keys, unknown kinds are omitted with a warning, and no version is tested yet.")),
                CapabilitySupport::new("rice.desktop-widgets", Unknown, Some("Desktop/lock widget format not verified; nothing generated.")),
                CapabilitySupport::new("rice.compositor-keybinds", Unsupported, Some("Keybinds belong to the compositor layer.")),
                CapabilitySupport::new("rice.window-rules", Unsupported, Some("Window rules belong to the compositor layer.")),
                CapabilitySupport::new("rice.compositor-layout", Unsupported, Some("Compositor layout belongs to the compositor layer.")),
                CapabilitySupport::new("preview.live", Unsupported, Some("No live preview; export is a sparse file the user installs manually.")),
                CapabilitySupport::new("install.user-scope", Partial, Some("Export writes to a user-chosen directory; installing into ~/.config/caelestia/ is a documented manual step.")),
            ],
        }
    }

    fn validate_project(&self, input: &ProjectInput<'_>) -> CompatibilityReport {
        CompatibilityReport {
            adapter_id: ADAPTER_ID.into(),
            target_id: "caelestia".into(),
            target_version: None,
            findings: findings(input.tokens),
        }
    }

    fn plan_export(
        &self,
        input: &ProjectInput<'_>,
        dest_dir: &Path,
    ) -> Result<ExportPlan, ProjectError> {
        self.plan_export_with_options(input, dest_dir, &serde_json::Map::new())
    }
}

impl CaelestiaAdapter {
    pub fn plan_export_with_options(
        &self,
        input: &ProjectInput<'_>,
        dest_dir: &Path,
        option_values: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<ExportPlan, ProjectError> {
        let tokens = input.tokens.ok_or_else(|| {
            ProjectError::new(
                "ADAPTER_NO_THEME",
                "project has no theme tokens to export for Caelestia",
            )
        })?;
        let schema = option_schema();
        let mut issues = input.manifest.validate();
        issues.extend(tokens.validate());
        issues.extend(schema.validate_values(option_values));
        if !issues.is_empty() {
            return Err(ProjectError::invalid(issues));
        }
        if dest_dir.exists() && !dest_dir.is_dir() {
            return Err(ProjectError::new(
                "EXPORT_DEST_INVALID",
                format!("{} exists and is not a directory", dest_dir.display()),
            ));
        }
        let effective = schema.effective_values(option_values);
        let bar_persistent = effective
            .get("bar.persistent")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let monitor_name = effective
            .get("monitor.name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let monitor_bar = effective
            .get("monitor.barPersistent")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !monitor_name.is_empty()
            && !monitor_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(ProjectError::new(
                "ADAPTER_OPTION_INVALID",
                format!("monitor name {monitor_name:?} is not a safe path segment"),
            ));
        }

        let mut warnings = vec![
            "Install manually: copy shell.json to ~/.config/caelestia/shell.json (merge with your existing sparse config; Studio never writes into the live Caelestia configuration). Colors are not included: Caelestia derives its scheme from the wallpaper.".to_string(),
            "No Caelestia version is tested by Studio yet; check the result on your install and keep your previous shell.json to revert.".to_string(),
        ];
        let shell_content = shell_json(tokens, bar_persistent);
        let rendered_issues = scarlix_adapter_sdk::validate_rendered_config(
            scarlix_adapter_sdk::ConfigFormat::Json,
            "shell.json",
            &shell_content,
        );
        if !rendered_issues.is_empty() {
            return Err(ProjectError::invalid(rendered_issues));
        }
        let mut files = vec![plan_file(
            dest_dir,
            "shell.json",
            shell_content.clone(),
            None,
            &mut warnings,
        )?];
        let mut manifest_files: Vec<(String, String)> =
            vec![("shell.json".into(), content_hash(&shell_content))];
        if !monitor_name.is_empty() {
            let rel = format!("monitors/{monitor_name}/shell.json");
            let content = monitor_shell_json(monitor_bar);
            manifest_files.push((rel.clone(), content_hash(&content)));
            files.push(plan_file(dest_dir, &rel, content, None, &mut warnings)?);
            warnings.push(format!(
                "Per-monitor override: copy {rel} to ~/.config/caelestia/{rel}; it wins over the global shell.json for that monitor."
            ));
        }
        let provenance =
            Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &input.manifest.project.id);
        let options_record: serde_json::Value = serde_json::from_str(
            &scarlix_adapter_sdk::render_options_json(&schema, option_values),
        )
        .expect("rendered options parse");
        let manifest_refs: Vec<(&str, &str)> = manifest_files
            .iter()
            .map(|(p, h)| (p.as_str(), h.as_str()))
            .collect();
        let manifest_content = adapter_export_manifest_json_ext(
            input.manifest,
            ADAPTER_ID,
            ADAPTER_VERSION,
            &manifest_refs,
            Some(serde_json::to_value(&provenance).expect("provenance serializes")),
            Some(options_record),
        );
        files.push(plan_file(
            dest_dir,
            EXPORT_MANIFEST_FILE,
            manifest_content,
            None,
            &mut warnings,
        )?);
        if files.iter().any(|f| f.action == "replace") {
            warnings.push(
                "existing files at the destination would be replaced; explicit approval is required to apply"
                    .into(),
            );
        }
        Ok(ExportPlan {
            adapter_id: ADAPTER_ID.into(),
            adapter_version: ADAPTER_VERSION.into(),
            project_id: input.manifest.project.id.clone(),
            project_name: input.manifest.project.name.clone(),
            project_version: input.manifest.project.version.clone(),
            format_version: input.manifest.format_version.clone(),
            dest_dir: dest_dir.display().to_string(),
            files,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_core::ProjectManifest;

    fn sample() -> (ProjectManifest, ThemeTokens) {
        let manifest = ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.0.0","project":{"id":"org.example.midnight-theme","name":"Midnight","version":"1.0.0","type":"theme"}}"#,
        )
        .unwrap();
        let tokens = ThemeTokens::from_json(
            r##"{"schemaVersion":"1.0.0","colors":{"background":"#10131a","surface":"#171b24","surfaceElevated":"#1f2531","primary":"#8ab4ff","secondary":"#c4a7e7","accent":"#7ee0c3","text":"#e8ecf4","textMuted":"#9aa4b5","border":"#2a3040","success":"#7ee0a3","warning":"#ffd479","danger":"#ff8a8a"},"typography":{"family":"Inter","sizeBase":14},"shape":{"radiusMedium":12},"spacing":{"sm":8,"md":12}}"##,
        )
        .unwrap();
        (manifest, tokens)
    }

    #[test]
    fn sparse_shell_json_only_verified_keys() {
        let (_, tokens) = sample();
        let text = shell_json(&tokens, true);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["appearance"]["rounding"]["scale"], 1.0);
        assert_eq!(value["appearance"]["font"]["clock"], "Inter");
        assert_eq!(value["bar"]["persistent"], true);
        // No invented color keys.
        assert!(value.get("colors").is_none());
        assert!(!text.contains("#8ab4ff"));
        // Deterministic.
        assert_eq!(text, shell_json(&tokens, true));
    }

    #[test]
    fn contract_checks_pass_and_no_version_claimed() {
        let (manifest, tokens) = sample();
        let adapter = CaelestiaAdapter;
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens),
        };
        let dest = std::env::temp_dir().join(format!("scarlix-caelestia-{}", std::process::id()));
        let failures = scarlix_adapter_sdk::contract::run_contract_checks(&adapter, &input, &dest);
        assert!(failures.is_empty(), "{failures:?}");
        assert!(adapter.manifest().targets[0].version.tested.is_empty());
        assert!(!adapter.detect_environment().version_tested);
    }

    #[test]
    fn per_monitor_override_planned_and_name_validated() {
        let (manifest, tokens) = sample();
        let adapter = CaelestiaAdapter;
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens),
        };
        let dest =
            std::env::temp_dir().join(format!("scarlix-caelestia-mon-{}", std::process::id()));
        let mut options = serde_json::Map::new();
        options.insert("monitor.name".into(), serde_json::json!("DP-1"));
        let plan = adapter
            .plan_export_with_options(&input, &dest, &options)
            .unwrap();
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == "monitors/DP-1/shell.json"));
        options.insert("monitor.name".into(), serde_json::json!("../evil"));
        assert!(adapter
            .plan_export_with_options(&input, &dest, &options)
            .is_err());
    }

    #[test]
    fn descriptor_is_switchable_but_actions_unverified() {
        let descriptor = shell_descriptor();
        assert!(descriptor.switchable());
        assert!(descriptor.validate().is_empty());
        assert!(descriptor
            .actions
            .iter()
            .all(|b| b.executable_argv().is_none()));
    }
}
