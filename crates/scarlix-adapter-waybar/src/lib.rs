//! Built-in Waybar adapter (Milestone R, third shell target).
//!
//! Verified against the installed Waybar **0.16.0** package on the
//! development machine (2026-12-25; see
//! `docs/adapters/waybar-verification.md`):
//!
//! - Config is JSONC named `config` or `config.jsonc` in
//!   `~/.config/waybar/` (man `waybar(5)`); styling is `style.css`
//!   in the same directory (GTK CSS, `@define-color` supported).
//! - Bar keys used here: `layer`, `position`
//!   (top/bottom/left/right), `height`/`width`, `spacing`,
//!   `modules-left`/`modules-center`/`modules-right`,
//!   `margin-top|bottom|left|right`, `reload_style_on_change`.
//! - Module names used here come from the installed man pages and
//!   the shipped default config (`/etc/xdg/waybar/config.jsonc`):
//!   `niri/workspaces`, `niri/window`, `niri/language`, `clock`
//!   (with `format`), `tray`, `network`, `bluetooth`, `pulseaudio`,
//!   `backlight`, `battery`, `mpris`, `cpu`, `memory`,
//!   `temperature`.
//! - CLI: `waybar [-c config] [-s style]` (`waybar --help`).
//!
//! Honest limits: Waybar is a bar only — no desktop/lock widgets,
//! launcher, notifications or control center. Universal kinds
//! without a verified Waybar module are **omitted with a warning**
//! in the export plan, never rendered as `custom/*` modules (those
//! carry shell commands, which a rice must not contain). Support is
//! claimed for 0.16.0 only; live rendering in a session stays
//! owner-verified. Upstream is MIT; no upstream code or config
//! content is copied — only the documented format is targeted.

use std::path::Path;

use scarlix_adapter_sdk::capability::CapabilitySupport;
use scarlix_adapter_sdk::compatibility::{CompatibilityFinding, CompatibilityStatus};
use scarlix_adapter_sdk::manifest::{
    Entrypoint, FeatureSupport, InstallationSupport, ManifestCapabilities, TargetRef, TargetVersion,
};
use scarlix_adapter_sdk::{
    AdapterManifest, CapabilityReport, CompatibilityReport, DesktopAdapter, EnvironmentInfo,
    ProjectInput, Provenance,
};
use scarlix_core::rice::{BarForm, BarPosition, RiceProject};
use scarlix_core::shell::{
    ReadinessProbe, ShellAction, ShellActionBinding, ShellDescriptor, ShellRuntimeKind,
    StopStrategy,
};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::{ProjectError, ProjectManifest, ThemeTokens};

pub const ADAPTER_ID: &str = "scarlix.waybar";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const TESTED_WAYBAR_VERSION: &str = "0.16.0";
pub const RICE_CONFIG_PATH: &str = "waybar/config.jsonc";
pub const RICE_STYLE_PATH: &str = "waybar/style.css";

pub struct WaybarAdapter;

/// Universal bar kind -> verified Waybar module name. `None` means
/// no verified module exists; the item is omitted with a warning.
pub fn waybar_module(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "workspaces" => "niri/workspaces",
        "active_window" => "niri/window",
        "keyboard_layout" => "niri/language",
        "clock" | "date" => "clock",
        "tray" => "tray",
        "network" => "network",
        "bluetooth" => "bluetooth",
        "volume" | "output_volume" => "pulseaudio",
        "brightness" => "backlight",
        "battery" => "battery",
        "media" => "mpris",
        "cpu" => "cpu",
        "ram" => "memory",
        "temp" => "temperature",
        _ => return None,
    })
}

fn lane_modules(rice: &RiceProject, lane: &str, omitted: &mut Vec<String>) -> Vec<String> {
    let items = match lane {
        "start" => &rice.shell.bar.start,
        "center" => &rice.shell.bar.center,
        _ => &rice.shell.bar.end,
    };
    let mut modules = Vec::new();
    for item in items.iter().filter(|i| i.enabled) {
        match waybar_module(&item.kind) {
            Some(module) => {
                if !modules.contains(&module.to_string()) {
                    modules.push(module.to_string());
                }
            }
            None => omitted.push(item.kind.clone()),
        }
    }
    modules
}

/// Render `config.jsonc` for a rice. Returns the content plus the
/// universal kinds that had to be omitted (no verified module).
pub fn render_waybar_config(rice: &RiceProject) -> (String, Vec<String>) {
    let bar = &rice.shell.bar;
    let mut omitted = Vec::new();
    let left = lane_modules(rice, "start", &mut omitted);
    let center = lane_modules(rice, "center", &mut omitted);
    let right = lane_modules(rice, "end", &mut omitted);
    let vertical = matches!(bar.position, BarPosition::Left | BarPosition::Right);
    let mut root = serde_json::Map::new();
    root.insert("layer".into(), serde_json::json!("top"));
    root.insert("position".into(), serde_json::json!(bar.position.as_str()));
    if vertical {
        root.insert(
            "width".into(),
            serde_json::json!(bar.thickness.round() as i64),
        );
    } else {
        root.insert(
            "height".into(),
            serde_json::json!(bar.thickness.round() as i64),
        );
    }
    root.insert(
        "spacing".into(),
        serde_json::json!(bar.widget_spacing.round() as i64),
    );
    if bar.form != BarForm::Strip {
        // Floating/pills/framed forms become real margins; a strip
        // stays flush with the screen edge.
        let edge = bar.margin_edge.round() as i64;
        let ends = bar.margin_ends.round() as i64;
        match bar.position {
            BarPosition::Top => {
                root.insert("margin-top".into(), serde_json::json!(edge));
                root.insert("margin-left".into(), serde_json::json!(ends));
                root.insert("margin-right".into(), serde_json::json!(ends));
            }
            BarPosition::Bottom => {
                root.insert("margin-bottom".into(), serde_json::json!(edge));
                root.insert("margin-left".into(), serde_json::json!(ends));
                root.insert("margin-right".into(), serde_json::json!(ends));
            }
            BarPosition::Left => {
                root.insert("margin-left".into(), serde_json::json!(edge));
                root.insert("margin-top".into(), serde_json::json!(ends));
                root.insert("margin-bottom".into(), serde_json::json!(ends));
            }
            BarPosition::Right => {
                root.insert("margin-right".into(), serde_json::json!(edge));
                root.insert("margin-top".into(), serde_json::json!(ends));
                root.insert("margin-bottom".into(), serde_json::json!(ends));
            }
        }
    }
    root.insert("modules-left".into(), serde_json::json!(left));
    root.insert("modules-center".into(), serde_json::json!(center));
    root.insert("modules-right".into(), serde_json::json!(right));
    root.insert("clock".into(), serde_json::json!({ "format": "{:%H:%M}" }));
    root.insert("reload_style_on_change".into(), serde_json::json!(true));
    let mut text = String::from(
        "// Generated by ScarLiX Studio from a universal rice. Edit the rice, not this file.\n",
    );
    text.push_str(
        &serde_json::to_string_pretty(&serde_json::Value::Object(root)).expect("waybar config"),
    );
    text.push('\n');
    (text, omitted)
}

fn is_hex_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

fn color(tokens: &ThemeTokens, name: &str, fallback: &str) -> String {
    tokens
        .colors
        .get(name)
        .filter(|c| is_hex_color(c))
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
}

fn rgba(hex: &str, alpha: f64) -> String {
    // Validate before slicing: a multibyte or non-hex color must
    // fall back, never panic or inject CSS (audit V12/S13).
    if !is_hex_color(hex) {
        return "rgba(0, 0, 0, 1.00)".to_string();
    }
    let parse = |range: std::ops::Range<usize>| u8::from_str_radix(&hex[range], 16).unwrap_or(0);
    if hex.len() == 7 {
        format!(
            "rgba({}, {}, {}, {:.2})",
            parse(1..3),
            parse(3..5),
            parse(5..7),
            alpha.clamp(0.0, 1.0)
        )
    } else {
        hex.to_string()
    }
}

/// Render `style.css` (GTK CSS) from the rice tokens and bar form.
pub fn render_waybar_style(rice: &RiceProject) -> String {
    let tokens = &rice.theme.tokens;
    let bar = &rice.shell.bar;
    let background = color(tokens, "background", "#10131a");
    let surface = color(tokens, "surface", "#171b24");
    let primary = color(tokens, "primary", "#8ab4ff");
    let text = color(tokens, "text", "#e8ecf4");
    let muted = color(tokens, "textMuted", "#9aa4b5");
    let border = color(tokens, "border", "#2a3040");
    let family = rice
        .apps
        .font_family
        .clone()
        .or_else(|| tokens.typography.as_ref().and_then(|t| t.family.clone()))
        .filter(|f| scarlix_core::validate::is_safe_font_family(f))
        .unwrap_or_else(|| "sans-serif".to_string());
    let size = tokens
        .typography
        .as_ref()
        .and_then(|t| t.size_base)
        .unwrap_or(14.0)
        .clamp(8.0, 32.0);
    let radius = if bar.form == BarForm::Strip {
        0.0
    } else {
        bar.radius
    };
    format!(
        "/* Generated by ScarLiX Studio from a universal rice. Edit the rice, not this file. */\n\
         @define-color background {background};\n\
         @define-color surface {surface};\n\
         @define-color primary {primary};\n\
         @define-color text {text};\n\
         @define-color text-muted {muted};\n\
         @define-color border {border};\n\
         \n\
         * {{\n    font-family: \"{family}\", sans-serif;\n    font-size: {size:.0}px;\n}}\n\
         \n\
         window#waybar {{\n    background-color: {bar_bg};\n    color: @text;\n    border: 1px solid @border;\n    border-radius: {radius:.0}px;\n}}\n\
         \n\
         #workspaces button {{\n    color: @text-muted;\n    padding: 0 6px;\n}}\n\
         #workspaces button.active {{\n    color: @primary;\n}}\n\
         \n\
         #clock, #battery, #network, #bluetooth, #pulseaudio, #backlight,\n\
         #cpu, #memory, #temperature, #mpris, #tray, #window, #language {{\n    padding: 0 {padding:.0}px;\n}}\n",
        bar_bg = rgba(&background, bar.background_opacity),
        padding = bar.padding.clamp(0.0, 40.0),
    )
}

/// Validate a rice for the Waybar target. Omitted kinds are not an
/// error (they are reported as plan warnings); a wrong shell target
/// or an invalid model is.
pub fn validate_rice_for_waybar(rice: &RiceProject) -> Result<(), ProjectError> {
    let mut issues = rice.validate();
    if rice.shell.target != "waybar" && rice.shell.target != "noctalia" {
        // A rice authored for another shell can still render its bar
        // here; only a target Studio does not know is refused.
        if !matches!(
            rice.shell.target.as_str(),
            "caelestia" | "dms" | "quickshell" | "waybar"
        ) {
            issues.push(scarlix_core::ValidationError::new(
                "shell.target",
                format!("unknown shell target {:?} (unknown)", rice.shell.target),
            ));
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(ProjectError::invalid(issues))
    }
}

/// Plan a Waybar rice export (config + style + universal model +
/// manifest) into a user-chosen directory. Diff/apply is the
/// transactional flow (Milestone G); installing into
/// `~/.config/waybar/` stays a manual step.
pub fn plan_waybar_rice_export(
    manifest: &ProjectManifest,
    rice: &RiceProject,
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let mut issues = manifest.validate();
    if let Err(e) = validate_rice_for_waybar(rice) {
        issues.extend(e.issues);
    }
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    if dest_dir.exists() && !dest_dir.is_dir() {
        return Err(ProjectError::new(
            "EXPORT_DEST_INVALID",
            format!("{} exists and is not a directory", dest_dir.display()),
        ));
    }
    let (config_content, omitted) = render_waybar_config(rice);
    let style_content = render_waybar_style(rice);
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &[
            (RICE_CONFIG_PATH, &content_hash(&config_content)),
            (RICE_STYLE_PATH, &content_hash(&style_content)),
            (scarlix_core::rice::RICE_PATH, &content_hash(&rice_content)),
        ],
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    let mut warnings = vec![format!(
        "Install manually: copy {RICE_CONFIG_PATH} and {RICE_STYLE_PATH} into ~/.config/waybar/ (keep your previous files to revert). Studio never writes into the live Waybar configuration. Format verified against Waybar {TESTED_WAYBAR_VERSION}; live rendering is owner-verified only."
    )];
    if !omitted.is_empty() {
        let mut kinds = omitted.clone();
        kinds.sort();
        kinds.dedup();
        warnings.push(format!(
            "Omitted bar items with no verified Waybar module (partial): {}. They are never rendered as custom modules because those carry shell commands.",
            kinds.join(", ")
        ));
    }
    if !rice.shell.desktop_widgets.is_empty() || !rice.shell.lock_widgets.is_empty() {
        warnings.push(
            "Desktop/lock widgets are not rendered: Waybar is a bar only (unsupported). They stay in rice/rice.json for other targets.".into(),
        );
    }
    let files = vec![
        plan_file(
            dest_dir,
            RICE_CONFIG_PATH,
            config_content,
            None,
            &mut warnings,
        )?,
        plan_file(
            dest_dir,
            RICE_STYLE_PATH,
            style_content,
            None,
            &mut warnings,
        )?,
        plan_file(
            dest_dir,
            scarlix_core::rice::RICE_PATH,
            rice_content,
            None,
            &mut warnings,
        )?,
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
            "existing files at the destination would be replaced; explicit approval is required to apply"
                .into(),
        );
    }
    Ok(ExportPlan {
        adapter_id: ADAPTER_ID.into(),
        adapter_version: ADAPTER_VERSION.into(),
        project_id: manifest.project.id.clone(),
        project_name: manifest.project.name.clone(),
        project_version: manifest.project.version.clone(),
        format_version: manifest.format_version.clone(),
        dest_dir: dest_dir.display().to_string(),
        files,
        warnings,
    })
}

pub fn shell_descriptor() -> ShellDescriptor {
    let unknown = |action: ShellAction| {
        ShellActionBinding::unknown(
            action,
            "Waybar is a bar only; it has no launcher/control-center/notification actions",
        )
    };
    ShellDescriptor {
        id: "waybar".into(),
        name: "Waybar".into(),
        adapter_id: ADAPTER_ID.into(),
        runtime: ShellRuntimeKind::NativeBinary,
        start_argv: vec!["waybar".into()],
        stop: StopStrategy::SignalExactPid,
        readiness: ReadinessProbe::ProcessAlive,
        actions: ShellAction::all().iter().map(|a| unknown(*a)).collect(),
        compositors: vec!["niri".into(), "hyprland".into(), "sway".into()],
        notes: format!(
            "Bar only (no launcher/notifications/widgets). Config format verified against Waybar {TESTED_WAYBAR_VERSION}."
        ),
    }
}

fn binary_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

impl DesktopAdapter for WaybarAdapter {
    fn manifest(&self) -> AdapterManifest {
        AdapterManifest {
            manifest_version: "1.0.0".into(),
            id: ADAPTER_ID.into(),
            name: "Waybar Adapter".into(),
            version: ADAPTER_VERSION.into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            description: format!(
                "Exports a Waybar config.jsonc + style.css from a universal rice (verified module names only; kinds without a module are omitted with a warning). Tested format: Waybar {TESTED_WAYBAR_VERSION}."
            ),
            license: "MIT".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "waybar".into(),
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
                id: "waybar".into(),
                version: TargetVersion {
                    minimum: None,
                    maximum: None,
                    tested: vec![TESTED_WAYBAR_VERSION.into()],
                },
            }],
            permissions: vec![
                "desktop.target.detect".into(),
                "filesystem.export.write".into(),
            ],
        }
    }

    fn detect_environment(&self) -> EnvironmentInfo {
        // Read-only PATH presence; no version flag is executed and
        // no user config is read.
        let installed = binary_in_path("waybar");
        EnvironmentInfo {
            adapter_id: ADAPTER_ID.into(),
            target_id: "waybar".into(),
            installed: Some(installed),
            version: None,
            version_tested: false,
            support_status: if installed { "unknown" } else { "not-installed" }.into(),
            warning: Some(format!(
                "Export format is verified against Waybar {TESTED_WAYBAR_VERSION}; the installed version was not probed, so check the result on your install."
            )),
            details: vec![if installed {
                "waybar binary found in PATH (version not probed)".into()
            } else {
                "waybar binary not found in PATH".into()
            }],
        }
    }

    fn shell_descriptor(&self) -> Option<ShellDescriptor> {
        Some(shell_descriptor())
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new("theme.colors", Adapted, Some("Tokens render as @define-color + GTK CSS in style.css.")),
                CapabilitySupport::new("theme.variant", Partial, Some("One style.css per export; light/dark files are not generated.")),
                CapabilitySupport::new("theme.typography", Adapted, Some("Family and base size render in the global CSS rule.")),
                CapabilitySupport::new("theme.spacing", Adapted, Some("Widget spacing and padding map to config spacing and CSS padding.")),
                CapabilitySupport::new("theme.opacity", Adapted, Some("Bar background opacity renders as rgba() in style.css.")),
                CapabilitySupport::new("theme.blur", Unsupported, Some("Waybar/GTK CSS has no verified blur rendering here; compositor blur is out of scope.")),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens.")),
                CapabilitySupport::new("widget.static", Unsupported, Some("Waybar has modules, not desktop widgets.")),
                CapabilitySupport::new("plugin.lifecycle", Unsupported, Some("No plugin format is generated; custom modules are refused (commands).")),
                CapabilitySupport::new("rice.bar-layout", Partial, Some("Lanes/position/thickness/margins render; kinds without a verified module are omitted with a warning.")),
                CapabilitySupport::new("rice.desktop-widgets", Unsupported, Some("Waybar is a bar only.")),
                CapabilitySupport::new("rice.compositor-keybinds", Unsupported, Some("Keybinds belong to the compositor layer (niri target).")),
                CapabilitySupport::new("rice.window-rules", Unsupported, Some("Window rules belong to the compositor layer (niri target).")),
                CapabilitySupport::new("rice.compositor-layout", Unsupported, Some("Compositor layout belongs to the compositor layer (niri target).")),
                CapabilitySupport::new("preview.live", Unsupported, Some("No live preview; export is files the user installs manually.")),
                CapabilitySupport::new("install.user-scope", Partial, Some("Export writes to a user-chosen directory; installing into ~/.config/waybar/ is a documented manual step.")),
            ],
        }
    }

    fn validate_project(&self, input: &ProjectInput<'_>) -> CompatibilityReport {
        let mut findings = vec![CompatibilityFinding::new(
            "waybar.bar.only",
            "shell",
            CompatibilityStatus::Partial,
            "Waybar renders the bar layer only; desktop/lock widgets, launcher and notifications have no Waybar equivalent.",
        )];
        if input.tokens.is_none() {
            findings.push(CompatibilityFinding::new(
                "waybar.theme.missing",
                "theme",
                CompatibilityStatus::Unsupported,
                "Project has no theme tokens; there is nothing to export for Waybar.",
            ));
        }
        CompatibilityReport {
            adapter_id: ADAPTER_ID.into(),
            target_id: "waybar".into(),
            target_version: Some(TESTED_WAYBAR_VERSION.into()),
            findings,
        }
    }

    fn plan_export(
        &self,
        input: &ProjectInput<'_>,
        dest_dir: &Path,
    ) -> Result<ExportPlan, ProjectError> {
        // Theme-only export: a minimal rice around the tokens so the
        // same renderer serves both entry points.
        let tokens = input.tokens.ok_or_else(|| {
            ProjectError::new(
                "ADAPTER_NO_THEME",
                "project has no theme tokens to export for Waybar",
            )
        })?;
        let mut rice = scarlix_core::rice::rice_from_template(
            "cozy-top",
            &input.manifest.project.name,
            tokens.clone(),
        )?;
        rice.shell.target = "waybar".into();
        plan_waybar_rice_export(input.manifest, &rice, dest_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_core::ProjectManifest;

    fn sample_rice() -> (ProjectManifest, RiceProject) {
        let manifest = ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.0.0","project":{"id":"org.example.my-rice","name":"Cozy","version":"1.0.0","type":"rice"}}"#,
        )
        .unwrap();
        let tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        let mut rice = scarlix_core::rice::rice_from_template("cozy-top", "Cozy", tokens).unwrap();
        rice.shell.target = "waybar".into();
        (manifest, rice)
    }

    #[test]
    fn config_maps_lanes_and_omits_unknown_kinds() {
        let (_, rice) = sample_rice();
        let (config, omitted) = render_waybar_config(&rice);
        let value: serde_json::Value = serde_json::from_str(
            config
                .lines()
                .skip(1)
                .collect::<Vec<_>>()
                .join("\n")
                .as_str(),
        )
        .unwrap();
        assert_eq!(value["position"], "top");
        assert_eq!(value["modules-left"][0], "niri/workspaces");
        assert_eq!(value["modules-center"][0], "clock");
        assert!(value["modules-right"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m == "pulseaudio"));
        // launcher/notifications/control-center/session have no module.
        assert!(omitted.contains(&"launcher".to_string()));
        assert!(!config.contains("custom/"));
        assert_eq!(config, render_waybar_config(&rice).0);
    }

    #[test]
    fn style_uses_tokens_and_opacity() {
        let (_, rice) = sample_rice();
        let style = render_waybar_style(&rice);
        assert!(style.contains("@define-color background #"));
        assert!(style.contains("rgba("));
        assert!(style.contains("window#waybar"));
    }

    #[test]
    fn plan_warns_about_omitted_and_widgets() {
        let (manifest, rice) = sample_rice();
        let dest = std::env::temp_dir().join(format!("scarlix-waybar-{}", std::process::id()));
        let plan = plan_waybar_rice_export(&manifest, &rice, &dest).unwrap();
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == RICE_CONFIG_PATH));
        assert!(plan.warnings.iter().any(|w| w.contains("Omitted")));
        assert!(plan.warnings.iter().any(|w| w.contains("bar only")));
    }

    #[test]
    fn contract_checks_pass() {
        let (manifest, rice) = sample_rice();
        let adapter = WaybarAdapter;
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&rice.theme.tokens),
        };
        let dest =
            std::env::temp_dir().join(format!("scarlix-waybar-contract-{}", std::process::id()));
        let failures = scarlix_adapter_sdk::contract::run_contract_checks(&adapter, &input, &dest);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(
            adapter.manifest().targets[0].version.tested,
            vec![TESTED_WAYBAR_VERSION.to_string()]
        );
    }
}
