//! Built-in DankMaterialShell (DMS) adapter skeleton (Milestone L2).
//!
//! What is verified (official `AvengeMedia/DankMaterialShell` core
//! README and `docs/IPC.md`, read 2026-12-23; see
//! `docs/adapters/dms-verification.md`):
//!
//! - Runtime: the `dms` CLI/daemon. `dms run [-d]` starts the shell,
//!   `dms restart` / `dms kill` manage it, `dms ipc <command>` sends
//!   IPC. IPC calls follow `dms ipc call <target> <function> [args]`
//!   with documented targets such as `audio` (`setvolume`,
//!   `increment`, `decrement`, `mute`), `brightness` (`set`), `night`
//!   (`toggle`) and `mpris`.
//! - It is a Quickshell-based shell for Wayland compositors
//!   (niri/Hyprland/Sway/labwc per upstream descriptions).
//!
//! Point 7 (2026-12-25): DMS renamed to Dux Shell in v2.0, config
//! moved to `~/.config/dms/`. The officially documented surface —
//! custom theme JSON and sparse `config.d/` drop-ins — is now
//! generated (partial). The full `settings.json` schema stays
//! internal (configVersion 54 on master, no official schema), so
//! barConfigs and the rest are never generated from scratch, and
//! no version is claimed as tested (not installed on hugox).

use std::path::Path;

use scarlix_adapter_sdk::capability::CapabilitySupport;
use scarlix_adapter_sdk::compatibility::{CompatibilityFinding, CompatibilityStatus};
use scarlix_adapter_sdk::manifest::{
    Entrypoint, FeatureSupport, InstallationSupport, ManifestCapabilities, TargetRef, TargetVersion,
};
use scarlix_adapter_sdk::Provenance;
use scarlix_adapter_sdk::{
    AdapterManifest, CapabilityReport, CompatibilityReport, DesktopAdapter, EnvironmentInfo,
    ProjectInput,
};
use scarlix_core::rice::RiceProject;
use scarlix_core::shell::{
    ReadinessProbe, ShellAction, ShellActionBinding, ShellDescriptor, ShellRuntimeKind,
    StopStrategy,
};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::ProjectError;

pub const ADAPTER_ID: &str = "scarlix.dms";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct DmsAdapter;

pub const THEME_PATH: &str = "dms/themes/scarlix-theme.json";
pub const DROPIN_PATH: &str = "dms/config.d/50-scarlix-studio.json";
/// DMS renamed to Dux Shell in v2.0 (2026-10-20); config moved to
/// ~/.config/dms/ with old DankMaterialShell paths as symlinks.
/// The custom-theme format and config.d drop-ins are the
/// officially documented surface (duxlabs.dev docs, read
/// 2026-12-25); the full settings.json schema stays internal
/// (configVersion 54 on master) and is never generated.
pub const DMS_DOCS_VERSION: &str = "2.2 (Dux Shell)";

fn color(rice: &RiceProject, name: &str, fallback: &str) -> String {
    rice.theme
        .tokens
        .colors
        .get(name)
        .filter(|v| v.len() == 7 && v.starts_with('#'))
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
}

/// Officially documented custom theme JSON: all 17 required
/// colors, single-mode flat object. Derived keys are left to DMS.
pub fn render_dms_theme(rice: &RiceProject) -> String {
    let c = |n: &str, f: &str| color(rice, n, f);
    let theme = serde_json::json!({
        "name": "ScarLiX Studio",
        "primary": c("primary", "#8ab4ff"),
        "primaryText": c("background", "#10131a"),
        "primaryContainer": c("surfaceElevated", "#1f2531"),
        "secondary": c("secondary", "#c4a7e7"),
        "surfaceTint": c("primary", "#8ab4ff"),
        "surface": c("surface", "#171b24"),
        "surfaceText": c("text", "#e8ecf4"),
        "surfaceVariant": c("surfaceElevated", "#1f2531"),
        "surfaceVariantText": c("textMuted", "#9aa4b5"),
        "surfaceContainerLowest": c("background", "#10131a"),
        "surfaceContainerLow": c("surface", "#171b24"),
        "surfaceContainer": c("surface", "#171b24"),
        "surfaceContainerHigh": c("surfaceElevated", "#1f2531"),
        "surfaceContainerHighest": c("surfaceElevated", "#1f2531"),
        "background": c("background", "#10131a"),
        "backgroundText": c("text", "#e8ecf4"),
        "outline": c("border", "#2a3040"),
        "error": c("danger", "#ff8a8a"),
        "warning": c("warning", "#ffd479"),
        "info": c("accent", "#7ee0c3"),
    });
    let mut text = serde_json::to_string_pretty(&theme).expect("theme serializes");
    text.push('\n');
    text
}

/// Sparse config.d drop-in: only documented keys, no
/// configVersion (hand-written files are read against the
/// current format without migrations). Drop-ins take precedence
/// over settings.json and merge shallowly by top-level key, so
/// barConfigs is deliberately not written here.
pub fn render_dms_dropin(rice: &RiceProject) -> String {
    let mut dropin = serde_json::json!({
        "currentThemeName": "custom",
        "customThemeFile": "~/.config/dms/themes/scarlix-theme.json",
    });
    if let Some(font) = rice
        .apps
        .font_family
        .as_deref()
        .filter(|f| !f.trim().is_empty())
    {
        dropin["fontFamily"] = serde_json::Value::String(font.to_string());
    }
    let mut text = serde_json::to_string_pretty(&dropin).expect("dropin serializes");
    text.push('\n');
    text
}

/// Rice export for DMS (point 7): custom theme + sparse drop-in
/// only. Bar/widget layout stays unknown for generation: the
/// barConfigs format is internal and changes between versions,
/// so Studio never writes it from scratch.
pub fn plan_dms_rice_export(
    manifest: &scarlix_core::ProjectManifest,
    rice: &RiceProject,
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let mut issues = manifest.validate();
    issues.extend(rice.validate());
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    if dest_dir.exists() && !dest_dir.is_dir() {
        return Err(ProjectError::new(
            "EXPORT_DEST_INVALID",
            format!("{} exists and is not a directory", dest_dir.display()),
        ));
    }
    let theme_content = render_dms_theme(rice);
    let dropin_content = render_dms_dropin(rice);
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &[
            (THEME_PATH, &content_hash(&theme_content)),
            (DROPIN_PATH, &content_hash(&dropin_content)),
            (scarlix_core::rice::RICE_PATH, &content_hash(&rice_content)),
        ],
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    let mut warnings = vec![
        format!(
            "Install manually: copy {THEME_PATH} to ~/.config/dms/themes/ and {DROPIN_PATH} to ~/.config/dms/config.d/ (pre-2.0: ~/.config/DankMaterialShell/). If DMS does not expand ~ in customThemeFile, replace it with the absolute path. The drop-in takes precedence over settings.json; deleting it rolls back. Studio never writes into the live DMS configuration. Format from official docs ({DMS_DOCS_VERSION}); live rendering is owner-verified only."
        ),
        "Bar/widget layout is not generated (partial): barConfigs is an internal, fast-changing format with no official schema. It stays in rice/rice.json for other targets.".into(),
    ];
    let files = vec![
        plan_file(dest_dir, THEME_PATH, theme_content, None, &mut warnings)?,
        plan_file(dest_dir, DROPIN_PATH, dropin_content, None, &mut warnings)?,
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

/// Shell-switching descriptor (L1). Only bindings documented in the
/// official IPC reference are marked verified; the rest stay unknown
/// and unexecutable.
pub fn shell_descriptor() -> ShellDescriptor {
    let ipc = "official DankMaterialShell docs/IPC.md (read 2026-12-23)";
    let unknown = |action: ShellAction, reason: &str| ShellActionBinding::unknown(action, reason);
    ShellDescriptor {
        id: "dms".into(),
        name: "DankMaterialShell".into(),
        adapter_id: ADAPTER_ID.into(),
        runtime: ShellRuntimeKind::NativeBinary,
        // `dms run` without -d stays in the foreground per the core
        // README, so the exact spawned PID is ours to stop.
        start_argv: vec!["dms".into(), "run".into()],
        stop: StopStrategy::IpcCommand {
            argv: vec!["dms".into(), "kill".into()],
        },
        readiness: ReadinessProbe::ProcessAlive,
        actions: vec![
            unknown(
                ShellAction::ToggleLauncher,
                "launcher IPC target name not verified from official docs yet",
            ),
            unknown(
                ShellAction::ToggleControlCenter,
                "control-center IPC target name not verified from official docs yet",
            ),
            unknown(
                ShellAction::ToggleNotifications,
                "notifications IPC target name not verified from official docs yet",
            ),
            unknown(
                ShellAction::TogglePowerMenu,
                "power-menu IPC target name not verified from official docs yet",
            ),
            unknown(
                ShellAction::LockScreen,
                "lock IPC target name not verified from official docs yet",
            ),
            unknown(
                ShellAction::Screenshot,
                "screenshot command not verified from official docs yet",
            ),
            ShellActionBinding::verified(
                ShellAction::VolumeUp,
                &["dms", "ipc", "call", "audio", "increment", "5"],
                ipc,
            ),
            ShellActionBinding::verified(
                ShellAction::VolumeDown,
                &["dms", "ipc", "call", "audio", "decrement", "5"],
                ipc,
            ),
            ShellActionBinding::verified(
                ShellAction::VolumeMute,
                &["dms", "ipc", "call", "audio", "mute"],
                ipc,
            ),
            unknown(
                ShellAction::BrightnessUp,
                "brightness IPC takes an absolute set value; no verified relative step",
            ),
            unknown(
                ShellAction::BrightnessDown,
                "brightness IPC takes an absolute set value; no verified relative step",
            ),
            unknown(
                ShellAction::MediaPlayPause,
                "mpris target is documented but the exact function name was not verified",
            ),
            unknown(
                ShellAction::MediaNext,
                "mpris target is documented but the exact function name was not verified",
            ),
            unknown(
                ShellAction::MediaPrevious,
                "mpris target is documented but the exact function name was not verified",
            ),
        ],
        compositors: vec!["niri".into(), "hyprland".into(), "sway".into()],
        notes: "DMS/Dux Shell. Runtime/IPC and custom-theme/drop-in surface verified from official docs; full settings schema internal, no version tested on hugox.".into(),
    }
}

fn binary_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

impl DesktopAdapter for DmsAdapter {
    fn manifest(&self) -> AdapterManifest {
        AdapterManifest {
            manifest_version: "1.0.0".into(),
            id: ADAPTER_ID.into(),
            name: "DankMaterialShell Adapter".into(),
            version: ADAPTER_VERSION.into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            description:
                "Runtime/IPC descriptor plus documented custom-theme and config.d drop-in export (partial). Full settings.json/barConfigs generation stays unknown: internal schema, no official stability guarantee."
                    .into(),
            license: "MIT".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "dms".into(),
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
                installation: InstallationSupport::default(),
            },
            targets: vec![TargetRef {
                id: "dms".into(),
                version: TargetVersion {
                    minimum: None,
                    maximum: None,
                    tested: vec![],
                },
            }],
            permissions: vec!["desktop.target.detect".into()],
        }
    }

    fn detect_environment(&self) -> EnvironmentInfo {
        let installed = binary_in_path("dms");
        EnvironmentInfo {
            adapter_id: ADAPTER_ID.into(),
            target_id: "dms".into(),
            installed: Some(installed),
            version: None,
            version_tested: false,
            support_status: if installed { "unknown" } else { "not-installed" }.into(),
            warning: Some(
                "No DMS version is tested by Studio yet; only the documented runtime/IPC and custom-theme/drop-in surface is used."
                    .into(),
            ),
            details: vec![if installed {
                "dms binary found in PATH (version not verified)".into()
            } else {
                "dms binary not found in PATH".into()
            }],
        }
    }

    fn shell_descriptor(&self) -> Option<ShellDescriptor> {
        Some(shell_descriptor())
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        let unknown = |id: &str, note: &str| CapabilitySupport::new(id, Unknown, Some(note));
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new("theme.colors", Adapted, Some("Custom theme JSON (17 required colors) from official docs; live rendering owner-verified only.")),
                CapabilitySupport::new("theme.variant", Adapted, Some("Single-mode custom theme; light/dark mode lives in session state and is never written.")),
                unknown("theme.typography", "settings.json schema unverified."),
                unknown("theme.spacing", "settings.json schema unverified."),
                unknown("theme.opacity", "settings.json schema unverified."),
                unknown("theme.blur", "settings.json schema unverified."),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens.")),
                unknown("widget.static", "DMS plugin/widget format not verified by Studio."),
                unknown("plugin.lifecycle", "DMS has a plugin system upstream, but its format is unverified here; Studio installs nothing."),
                unknown("rice.bar-layout", "barConfigs is internal and fast-changing with no official schema; never generated from scratch (read-modify-write only, not implemented)."),
                unknown("rice.desktop-widgets", "DMS settings.json schema unverified; nothing generated."),
                CapabilitySupport::new("rice.compositor-keybinds", Unsupported, Some("Keybinds belong to the compositor layer.")),
                CapabilitySupport::new("rice.window-rules", Unsupported, Some("Window rules belong to the compositor layer.")),
                CapabilitySupport::new("rice.compositor-layout", Unsupported, Some("Compositor layout belongs to the compositor layer.")),
                CapabilitySupport::new("preview.live", Unsupported, Some("No live preview.")),
                unknown("install.user-scope", "Install layout unverified; nothing is written."),
            ],
        }
    }

    fn validate_project(&self, _input: &ProjectInput<'_>) -> CompatibilityReport {
        CompatibilityReport {
            adapter_id: ADAPTER_ID.into(),
            target_id: "dms".into(),
            target_version: None,
            findings: vec![
                CompatibilityFinding::new(
                    "dms.theme.unknown",
                    "theme",
                    CompatibilityStatus::Adapted,
                    "Custom theme JSON and sparse config.d drop-ins are documented upstream and generated (partial); the full settings.json schema is internal, so bar layout stays unknown.",
                ),
                CompatibilityFinding::new(
                    "dms.version.unknown",
                    "target.version",
                    CompatibilityStatus::Unknown,
                    "No DMS version has been tested by Studio (not installed on the development machine).",
                ),
                CompatibilityFinding::new(
                    "dms.runtime.verified",
                    "shell.runtime",
                    CompatibilityStatus::Adapted,
                    "Runtime and IPC surface (dms run/kill, dms ipc call <target> <function>) are verified from official docs, so DMS participates in shell switching and shell-agnostic actions.",
                ),
            ],
        }
    }

    fn plan_export(
        &self,
        input: &ProjectInput<'_>,
        dest_dir: &Path,
    ) -> Result<ExportPlan, ProjectError> {
        let tokens = input.tokens.ok_or_else(|| {
            ProjectError::new(
                "ADAPTER_NO_THEME",
                "project has no theme tokens to export for DMS",
            )
        })?;
        let rice = scarlix_core::rice::rice_from_template(
            "cozy-top",
            &input.manifest.project.name,
            tokens.clone(),
        )?;
        plan_dms_rice_export(input.manifest, &rice, dest_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_core::{ProjectManifest, ThemeTokens};

    #[test]
    fn contract_checks_pass_with_partial_theme() {
        let manifest = ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.0.0","project":{"id":"org.example.midnight-theme","name":"Midnight","version":"1.0.0","type":"theme"}}"#,
        )
        .unwrap();
        let tokens = ThemeTokens::from_json(
            r##"{"schemaVersion":"1.0.0","colors":{"background":"#10131a","surface":"#171b24","surfaceElevated":"#1f2531","primary":"#8ab4ff","secondary":"#c4a7e7","accent":"#7ee0c3","text":"#e8ecf4","textMuted":"#9aa4b5","border":"#2a3040","success":"#7ee0a3","warning":"#ffd479","danger":"#ff8a8a"}}"##,
        )
        .unwrap();
        let adapter = DmsAdapter;
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens),
        };
        let dest = std::env::temp_dir().join(format!("scarlix-dms-{}", std::process::id()));
        let failures = scarlix_adapter_sdk::contract::run_contract_checks(&adapter, &input, &dest);
        assert!(failures.is_empty(), "{failures:?}");
        // Documented surface exports: custom theme + drop-in.
        let plan = adapter.plan_export(&input, &dest).unwrap();
        assert!(plan.files.iter().any(|f| f.relative_path == THEME_PATH));
        assert!(plan.files.iter().any(|f| f.relative_path == DROPIN_PATH));
        let theme: serde_json::Value = serde_json::from_str(&render_dms_theme(
            &scarlix_core::rice::rice_from_template("cozy-top", "Test", tokens.clone()).unwrap(),
        ))
        .unwrap();
        for key in [
            "primary",
            "surface",
            "background",
            "outline",
            "surfaceContainerHighest",
        ] {
            assert!(theme.get(key).is_some(), "missing {key}");
        }
        assert!(adapter.manifest().targets[0].version.tested.is_empty());
    }

    #[test]
    fn descriptor_verified_actions_only_where_documented() {
        let descriptor = shell_descriptor();
        assert!(descriptor.switchable());
        assert!(descriptor.validate().is_empty());
        let volume = descriptor.binding(ShellAction::VolumeUp).unwrap();
        assert_eq!(
            volume.executable_argv().unwrap(),
            ["dms", "ipc", "call", "audio", "increment", "5"]
        );
        let launcher = descriptor.binding(ShellAction::ToggleLauncher).unwrap();
        assert!(launcher.executable_argv().is_none());
    }
}
