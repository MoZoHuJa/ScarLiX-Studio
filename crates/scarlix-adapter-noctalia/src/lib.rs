//! Built-in Noctalia adapter (guide section 8.4, Milestone D).
//!
//! Everything target-specific here is based on verification against
//! Noctalia 5.8.0 — see `docs/adapters/noctalia-verification.md` in
//! the repository for the evidence. Summary of the verified theme
//! mechanism:
//!
//! - A custom palette is a JSON file (format `version: 2`) with
//!   `dark`/`light` variants; each variant sets 15 color roles
//!   (`primary`, `on_primary`, `secondary`, `on_secondary`,
//!   `tertiary`, `on_tertiary`, `error`, `on_error`, `surface`,
//!   `on_surface`, `surface_container`, `on_surface_variant`,
//!   `outline_variant`, `hover`, `on_hover`) plus optional terminal
//!   colors. If `light` is omitted, the dark variant serves both.
//! - The file lives in `~/.config/noctalia/palettes/<Name>.json`
//!   and is selected in `~/.config/noctalia/*.toml` via
//!   `[theme] source = "custom"`, `custom_palette = "<Name>"`.
//! - Verified on the installed 5.8.0 binary: it accepts such a
//!   palette via `noctalia theme --theme-json` and validates a
//!   config selecting it via `noctalia config validate`.
//!
//! The adapter only ever *plans* an export into a user-chosen
//! directory (ADR-004). It never writes into the live Noctalia
//! configuration; installation is a documented manual step.

pub mod plugin_scaffold;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use scarlix_adapter_sdk::capability::CapabilitySupport;
use scarlix_adapter_sdk::compatibility::{CompatibilityFinding, CompatibilityStatus};
use scarlix_adapter_sdk::manifest::{
    Entrypoint, FeatureSupport, InstallationSupport, ManifestCapabilities, TargetRef, TargetVersion,
};
use scarlix_adapter_sdk::{
    AdapterManifest, CapabilityReport, CompatibilityReport, DesktopAdapter, EnvironmentInfo,
    ProjectInput,
};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::{ProjectError, ThemeTokens};
use serde::Serialize;

pub const ADAPTER_ID: &str = "scarlix.noctalia";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Only version actually verified (installed binary + upstream docs).
pub const TESTED_NOCTALIA_VERSION: &str = "5.8.0";
/// Palette JSON format version emitted by this adapter.
pub const PALETTE_FORMAT_VERSION: u32 = 2;

pub struct NoctaliaAdapter;

fn color<'a>(tokens: &'a ThemeTokens, name: &str) -> &'a str {
    tokens
        .colors
        .get(name)
        .map(String::as_str)
        .unwrap_or("#000000")
}

/// One SUDP-token -> Noctalia-role mapping with its honesty status.
struct Mapping {
    feature_path: &'static str,
    role: &'static str,
    status: CompatibilityStatus,
    explanation: &'static str,
}

const MAPPINGS: &[Mapping] = &[
    Mapping { feature_path: "colors.primary", role: "primary", status: CompatibilityStatus::Native, explanation: "Primary accent maps directly to the palette primary role." },
    Mapping { feature_path: "colors.secondary", role: "secondary", status: CompatibilityStatus::Native, explanation: "Secondary accent maps directly to the palette secondary role." },
    Mapping { feature_path: "colors.accent", role: "tertiary", status: CompatibilityStatus::Adapted, explanation: "SUDP accent becomes the Noctalia tertiary accent; there is no separate accent role." },
    Mapping { feature_path: "colors.danger", role: "error", status: CompatibilityStatus::Native, explanation: "Danger maps directly to the palette error role." },
    Mapping { feature_path: "colors.surface", role: "surface", status: CompatibilityStatus::Native, explanation: "Surface is the main shell background role in both models." },
    Mapping { feature_path: "colors.text", role: "on_surface", status: CompatibilityStatus::Native, explanation: "Text maps to on_surface, the primary text role." },
    Mapping { feature_path: "colors.surfaceElevated", role: "surface_container", status: CompatibilityStatus::Adapted, explanation: "Elevated surface becomes surface_container (cards/capsules/controls); higher container steps are derived by Noctalia." },
    Mapping { feature_path: "colors.textMuted", role: "on_surface_variant", status: CompatibilityStatus::Native, explanation: "Muted text maps to on_surface_variant, the secondary text role." },
    Mapping { feature_path: "colors.border", role: "outline_variant", status: CompatibilityStatus::Adapted, explanation: "Border becomes outline_variant (borders/separators); there is no stronger outline role in the palette file." },
    Mapping { feature_path: "colors.background", role: "on_primary/on_secondary/on_tertiary/on_error", status: CompatibilityStatus::Partial, explanation: "The palette has no background role (surface is the shell background). SUDP background is reused as the on_* text color for accents, which assumes a dark theme; the background value itself is not exported as a surface." },
];

fn palette_variant(tokens: &ThemeTokens) -> serde_json::Value {
    let background = color(tokens, "background");
    let mut variant = BTreeMap::new();
    variant.insert("primary", color(tokens, "primary"));
    variant.insert("on_primary", background);
    variant.insert("secondary", color(tokens, "secondary"));
    variant.insert("on_secondary", background);
    variant.insert("tertiary", color(tokens, "accent"));
    variant.insert("on_tertiary", background);
    variant.insert("error", color(tokens, "danger"));
    variant.insert("on_error", background);
    variant.insert("surface", color(tokens, "surface"));
    variant.insert("on_surface", color(tokens, "text"));
    variant.insert("surface_container", color(tokens, "surfaceElevated"));
    variant.insert("on_surface_variant", color(tokens, "textMuted"));
    variant.insert("outline_variant", color(tokens, "border"));
    variant.insert("hover", color(tokens, "surfaceElevated"));
    variant.insert("on_hover", color(tokens, "text"));
    let mut value = serde_json::to_value(variant).expect("palette variant serializes");
    // Terminal colors derived from the same tokens (adapted: SUDP has
    // no ANSI palette, so hues are approximated from semantic colors).
    value["terminal"] = serde_json::json!({
        "background": background,
        "foreground": color(tokens, "text"),
        "cursor": color(tokens, "primary"),
        "cursor_text": background,
        "selection_bg": color(tokens, "primary"),
        "selection_fg": background,
        "normal": {
            "black": color(tokens, "surface"),
            "red": color(tokens, "danger"),
            "green": color(tokens, "success"),
            "yellow": color(tokens, "warning"),
            "blue": color(tokens, "primary"),
            "magenta": color(tokens, "accent"),
            "cyan": color(tokens, "secondary"),
            "white": color(tokens, "text"),
        },
        "bright": {
            "black": color(tokens, "textMuted"),
            "red": color(tokens, "danger"),
            "green": color(tokens, "success"),
            "yellow": color(tokens, "warning"),
            "blue": color(tokens, "primary"),
            "magenta": color(tokens, "accent"),
            "cyan": color(tokens, "secondary"),
            "white": color(tokens, "text"),
        },
    });
    value
}

/// Deterministic Noctalia palette JSON (format version 2, dark
/// variant only — Noctalia then uses it for both modes, which the
/// compatibility report states honestly).
pub fn palette_json(tokens: &ThemeTokens) -> String {
    let value = serde_json::json!({
        "version": PALETTE_FORMAT_VERSION,
        "dark": palette_variant(tokens),
    });
    let mut text = serde_json::to_string_pretty(&value).expect("palette serializes");
    text.push('\n');
    text
}

/// Palette file name from the project name: ASCII alphanumerics,
/// `-` and `_` kept, everything else becomes `-`.
pub fn palette_file_name(project_name: &str) -> String {
    let mut name: String = project_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    while name.starts_with('-') {
        name.remove(0);
    }
    while name.ends_with('-') {
        name.pop();
    }
    if name.is_empty() {
        name = "ScarLiXTheme".to_string();
    }
    format!("{name}.json")
}

fn findings(tokens: Option<&ThemeTokens>) -> Vec<CompatibilityFinding> {
    let mut out = Vec::new();
    for mapping in MAPPINGS {
        out.push(CompatibilityFinding::new(
            &format!("noctalia.{}", mapping.feature_path),
            mapping.feature_path,
            mapping.status,
            format!(
                "{} -> {}: {}",
                mapping.feature_path, mapping.role, mapping.explanation
            ),
        ));
    }
    out.push(CompatibilityFinding::new(
        "noctalia.colors.success",
        "colors.success",
        CompatibilityStatus::Partial,
        "No success role exists in a Noctalia palette; the color is used only as terminal green.",
    ));
    out.push(CompatibilityFinding::new(
        "noctalia.colors.warning",
        "colors.warning",
        CompatibilityStatus::Partial,
        "No warning role exists in a Noctalia palette; the color is used only as terminal yellow.",
    ));
    out.push(CompatibilityFinding::new(
        "noctalia.variant.light",
        "theme.variant",
        CompatibilityStatus::Partial,
        "Only a dark variant is exported; Noctalia uses it for light mode too until a light variant exists in SUDP.",
    ));
    for (path, label) in [
        ("typography", "Typography"),
        ("shape", "Shape"),
        ("spacing", "Spacing"),
        ("effects", "Effects (opacity/blur)"),
    ] {
        let present = tokens.is_some_and(|t| match path {
            "typography" => t.typography.is_some(),
            "shape" => t.shape.is_some(),
            "spacing" => t.spacing.is_some(),
            _ => t.effects.is_some(),
        });
        if present {
            out.push(CompatibilityFinding::new(
                &format!("noctalia.{path}"),
                path,
                CompatibilityStatus::Unsupported,
                format!("{label} tokens have no equivalent in a Noctalia palette file (colors only) and are not exported."),
            ));
        }
    }
    out
}

impl DesktopAdapter for NoctaliaAdapter {
    fn manifest(&self) -> AdapterManifest {
        AdapterManifest {
            manifest_version: "1.0.0".into(),
            id: ADAPTER_ID.into(),
            name: "Noctalia Adapter".into(),
            version: ADAPTER_VERSION.into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            description:
                "Exports SUDP theme colors as a Noctalia custom palette (format version 2) and generates a verified Noctalia plugin scaffold from a widget descriptor.".into(),
            license: "LicenseRef-Proprietary".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "noctalia".into(),
            },
            capabilities: ManifestCapabilities {
                environment_detection: true,
                theme: FeatureSupport {
                    validate: true,
                    export: true,
                    preview: false,
                },
                widget: FeatureSupport {
                    validate: true,
                    export: true,
                    preview: false,
                },
                plugin: FeatureSupport {
                    validate: true,
                    export: true,
                    preview: false,
                },
                installation: InstallationSupport {
                    plan: true,
                    apply: false,
                    uninstall_plan: true,
                },
            },
            targets: vec![TargetRef {
                id: "noctalia".into(),
                version: TargetVersion {
                    minimum: None,
                    maximum: None,
                    tested: vec![TESTED_NOCTALIA_VERSION.into()],
                },
            }],
            permissions: vec![
                "desktop.target.detect".into(),
                "filesystem.export.write".into(),
            ],
        }
    }

    fn detect_environment(&self) -> EnvironmentInfo {
        // Read-only detection: ask the installed binary its version.
        // No user configuration is read.
        let output = Command::new("noctalia").arg("--version").output();
        match output {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                // Verified output shape: "noctalia v5.8.0 (v5.8.0)".
                let version = text
                    .split_whitespace()
                    .find_map(|part| part.strip_prefix('v'))
                    .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
                    .map(str::to_string);
                EnvironmentInfo {
                    adapter_id: ADAPTER_ID.into(),
                    target_id: "noctalia".into(),
                    installed: Some(true),
                    version_tested: version.as_deref() == Some(TESTED_NOCTALIA_VERSION),
                    version,
                    details: vec![format!("noctalia --version: {text}")],
                }
            }
            _ => EnvironmentInfo {
                adapter_id: ADAPTER_ID.into(),
                target_id: "noctalia".into(),
                installed: Some(false),
                version: None,
                version_tested: false,
                details: vec!["noctalia binary not found in PATH".into()],
            },
        }
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new("theme.colors", Adapted, Some("12 SUDP colors map to the 15 palette roles; success/warning only reach terminal colors, background is reused as on_* text.")),
                CapabilitySupport::new("theme.typography", Unsupported, Some("A Noctalia palette file carries colors only.")),
                CapabilitySupport::new("theme.spacing", Unsupported, Some("A Noctalia palette file carries colors only.")),
                CapabilitySupport::new("theme.opacity", Unsupported, Some("Panel opacity is shell configuration, not palette data; not exported.")),
                CapabilitySupport::new("theme.blur", Unsupported, Some("Blur is shell/compositor configuration, not palette data; not exported.")),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens and palettes carry no icons.")),
                CapabilitySupport::new("widget.static", Adapted, Some("A widget descriptor becomes a bar widget entry in a generated plugin.toml scaffold (verified format, plugin_api 3); static glyph + label.")),
                CapabilitySupport::new("widget.dynamic-data", Partial, Some("Data providers are declared and reported, but the scaffold does not read them yet; no generated Luau implementation.")),
                CapabilitySupport::new("widget.refresh-control", Adapted, Some("defaultIntervalMs maps to noctalia.setUpdateInterval; minimumIntervalMs is not enforced.")),
                CapabilitySupport::new("plugin.lifecycle", Partial, Some("Scaffold generation only: ScarLiX Studio never installs, enables or executes plugins; that stays an explicit user action in Noctalia.")),
                CapabilitySupport::new("preview.live", Unsupported, Some("No live preview; export is a file the user installs manually.")),
                CapabilitySupport::new("install.user-scope", Partial, Some("Export writes to a user-chosen directory; installing into ~/.config/noctalia/palettes/ is a documented manual step, never automatic.")),
            ],
        }
    }

    fn validate_project(&self, input: &ProjectInput<'_>) -> CompatibilityReport {
        CompatibilityReport {
            adapter_id: ADAPTER_ID.into(),
            target_id: "noctalia".into(),
            target_version: Some(TESTED_NOCTALIA_VERSION.into()),
            findings: findings(input.tokens),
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
                "project has no theme tokens to export for Noctalia",
            )
        })?;
        let mut issues = input.manifest.validate();
        issues.extend(tokens.validate());
        if !issues.is_empty() {
            return Err(ProjectError::invalid(issues));
        }
        if dest_dir.exists() && !dest_dir.is_dir() {
            return Err(ProjectError::new(
                "EXPORT_DEST_INVALID",
                format!("{} exists and is not a directory", dest_dir.display()),
            ));
        }
        let palette_name = palette_file_name(&input.manifest.project.name);
        let palette_rel = format!("palettes/{palette_name}");
        let palette_content = palette_json(tokens);
        let palette_hash = content_hash(&palette_content);
        let manifest_content = adapter_export_manifest_json(
            input.manifest,
            ADAPTER_ID,
            ADAPTER_VERSION,
            &[(&palette_rel, &palette_hash)],
        );
        let mut warnings = vec![
            format!(
                "Install manually: copy {palette_rel} to ~/.config/noctalia/palettes/ and set [theme] source = \"custom\", custom_palette = \"{}\" in ~/.config/noctalia/*.toml. ScarLiX Studio never writes into the live Noctalia configuration.",
                palette_name.trim_end_matches(".json")
            ),
            "Only a dark palette variant is exported; Noctalia uses it for light mode too.".into(),
        ];
        let files = vec![
            plan_file(dest_dir, &palette_rel, palette_content, None, &mut warnings)?,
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

/// Serializable summary for docs/UI: verified target facts.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoctaliaFacts {
    pub tested_version: &'static str,
    pub palette_format_version: u32,
    pub palette_dir: &'static str,
}

pub fn facts() -> NoctaliaFacts {
    NoctaliaFacts {
        tested_version: TESTED_NOCTALIA_VERSION,
        palette_format_version: PALETTE_FORMAT_VERSION,
        palette_dir: "~/.config/noctalia/palettes/",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_adapter_sdk::contract::run_contract_checks;
    use scarlix_core::ProjectManifest;

    fn sample() -> (ProjectManifest, ThemeTokens) {
        let manifest = ProjectManifest::from_json(include_str!(
            "../../../examples/themes/midnight/project.sudp.json"
        ))
        .unwrap();
        let tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        (manifest, tokens)
    }

    #[test]
    fn golden_palette_matches_fixture() {
        let (_, tokens) = sample();
        let expected = include_str!("../tests/fixtures/midnight-palette.json");
        assert_eq!(palette_json(&tokens), expected);
        // The fixture is a valid palette v2 shape: 15 roles + terminal.
        let value: serde_json::Value = serde_json::from_str(expected).unwrap();
        assert_eq!(value["version"], 2);
        let dark = value["dark"].as_object().unwrap();
        for role in [
            "primary",
            "on_primary",
            "secondary",
            "on_secondary",
            "tertiary",
            "on_tertiary",
            "error",
            "on_error",
            "surface",
            "on_surface",
            "surface_container",
            "on_surface_variant",
            "outline_variant",
            "hover",
            "on_hover",
            "terminal",
        ] {
            assert!(dark.contains_key(role), "missing role {role}");
        }
    }

    #[test]
    fn contract_checks_pass() {
        let (manifest, tokens) = sample();
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens),
        };
        let dest =
            std::env::temp_dir().join(format!("scarlix-noctalia-contract-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        let failures = run_contract_checks(&NoctaliaAdapter, &input, &dest);
        assert_eq!(failures, Vec::<String>::new());
    }

    #[test]
    fn compatibility_report_is_honest() {
        let (manifest, tokens) = sample();
        let report = NoctaliaAdapter.validate_project(&ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens),
        });
        assert!(report.count(CompatibilityStatus::Native) >= 5);
        assert!(report.count(CompatibilityStatus::Unsupported) >= 4);
        assert!(report.findings.iter().any(
            |f| f.feature_path == "colors.success" && f.status == CompatibilityStatus::Partial
        ));
    }

    #[test]
    fn palette_file_name_sanitized() {
        assert_eq!(palette_file_name("Midnight"), "Midnight.json");
        assert_eq!(palette_file_name("My Theme!"), "My-Theme.json");
        assert_eq!(palette_file_name("!!!"), "ScarLiXTheme.json");
    }
}
