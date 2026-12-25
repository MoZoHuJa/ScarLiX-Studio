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
//! What is **not** verified, and therefore stays `unknown` here: the
//! `settings.json` schema (its location under
//! `~/.config/DankMaterialShell/` is widely documented, but Studio
//! has not verified the key schema from an official source or a real
//! install), any version, and launcher/control-center IPC target
//! names. Theme export is refused with the limit named instead of
//! guessing a settings file. Installing DMS on a test machine and
//! verifying the schema is the documented next step.

use std::path::Path;

use scarlix_adapter_sdk::capability::CapabilitySupport;
use scarlix_adapter_sdk::compatibility::{CompatibilityFinding, CompatibilityStatus};
use scarlix_adapter_sdk::manifest::{
    Entrypoint, FeatureSupport, InstallationSupport, ManifestCapabilities, TargetRef, TargetVersion,
};
use scarlix_adapter_sdk::{
    AdapterManifest, CapabilityReport, CompatibilityReport, DesktopAdapter, EnvironmentInfo,
    ProjectInput,
};
use scarlix_core::shell::{
    ReadinessProbe, ShellAction, ShellActionBinding, ShellDescriptor, ShellRuntimeKind,
    StopStrategy,
};
use scarlix_core::theme_engine::ExportPlan;
use scarlix_core::ProjectError;

pub const ADAPTER_ID: &str = "scarlix.dms";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct DmsAdapter;

/// Rice export for DMS (Milestone R): refused with the limit named.
/// The `settings.json` schema has not been verified from an
/// official source or a real install (DMS is not installed on the
/// development machine), so Studio generates nothing rather than
/// guessing a settings file.
pub fn plan_dms_rice_export(
    _manifest: &scarlix_core::ProjectManifest,
    _rice: &scarlix_core::rice::RiceProject,
    _dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    Err(ProjectError::new(
        "ADAPTER_FORMAT_UNKNOWN",
        "DMS rice export is unknown: the settings.json schema is not verified yet and DMS is not installed on the development machine. Studio refuses to guess a settings file (docs/adapters/dms-verification.md).",
    ))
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
        notes: "Quickshell + Go shell. Runtime/IPC verified from official docs; settings.json schema and versions unverified, theme export refused until verified on a real install.".into(),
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
                "Runtime/IPC descriptor for shell switching. Theme/settings export is unknown and refused until the settings schema is verified on a real install."
                    .into(),
            license: "LicenseRef-Proprietary".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "dms".into(),
            },
            capabilities: ManifestCapabilities {
                environment_detection: true,
                theme: FeatureSupport {
                    validate: true,
                    export: false,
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
                "No DMS version is tested by Studio yet and the settings schema is unverified; only the documented runtime/IPC surface is used."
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
                unknown("theme.colors", "settings.json schema unverified; theme export refused rather than guessed."),
                unknown("theme.variant", "Dark/light mechanism unverified from official sources."),
                unknown("theme.typography", "settings.json schema unverified."),
                unknown("theme.spacing", "settings.json schema unverified."),
                unknown("theme.opacity", "settings.json schema unverified."),
                unknown("theme.blur", "settings.json schema unverified."),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens.")),
                unknown("widget.static", "DMS plugin/widget format not verified by Studio."),
                unknown("plugin.lifecycle", "DMS has a plugin system upstream, but its format is unverified here; Studio installs nothing."),
                unknown("rice.bar-layout", "DMS settings.json schema unverified (not installed on the development machine); rice export refused rather than guessed (Milestone R)."),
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
                    CompatibilityStatus::Unknown,
                    "The DMS settings.json schema has not been verified from an official source or a real install, so theme support is unknown and export is refused.",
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
        _input: &ProjectInput<'_>,
        _dest_dir: &Path,
    ) -> Result<ExportPlan, ProjectError> {
        Err(ProjectError::new(
            "ADAPTER_FORMAT_UNKNOWN",
            "DMS settings.json schema is not verified yet; Studio refuses to guess a settings file. Verify the schema on a real DMS install first (docs/adapters/dms-verification.md).",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_core::{ProjectManifest, ThemeTokens};

    #[test]
    fn contract_checks_pass_with_unknown_theme() {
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
        // Export refuses with the limit named.
        let err = adapter.plan_export(&input, &dest).unwrap_err();
        assert_eq!(err.code, "ADAPTER_FORMAT_UNKNOWN");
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
