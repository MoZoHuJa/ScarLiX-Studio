//! Built-in Noctalia adapter (guide section 8.4, Milestone D).
//!
//! Everything target-specific here is based on verification against
//! Noctalia 5.8.0 — see `docs/adapters/noctalia-verification.md` in
//! the repository for the evidence. Summary of the verified theme
//! mechanism:
//!
//! - A custom palette is a JSON file (format `version: 2`) with
//!   `dark`/`light` variants (Milestone J3 exports dark, light or
//!   both; the variant the tokens are not is derived atomically by
//!   the core Theme Engine); each variant sets 15 color roles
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

pub mod capture;
pub mod niri_overlay;
pub mod plugin_api;
pub mod plugin_scaffold;
pub mod release;
pub mod rice_layout;
pub mod version;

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
    OptionField, OptionKind, OptionSchema, ProjectInput, Provenance,
};
use scarlix_core::palette::{
    contrast_ratio, specialize_tokens, tokens_variant, variant_pair, ThemeVariant,
};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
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
    Mapping { feature_path: "colors.background", role: "on_primary/on_secondary/on_tertiary/on_error", status: CompatibilityStatus::Partial, explanation: "The palette has no background role (surface is the shell background). Background and text are the on_* candidates for accents, chosen per role by contrast; the background value itself is not exported as a surface." },
];

/// Text color on an accent role: whichever of background/text
/// contrasts better with the accent. For a dark theme that is the
/// dark background (the original mapping); for a light theme it is
/// usually the light background on a mid-tone accent. Choosing by
/// contrast keeps `on_*` readable in both variants (J3).
fn on_color<'a>(tokens: &'a ThemeTokens, accent: &str) -> &'a str {
    let background = color(tokens, "background");
    let text = color(tokens, "text");
    let bg_ratio = contrast_ratio(background, accent).unwrap_or(1.0);
    let text_ratio = contrast_ratio(text, accent).unwrap_or(1.0);
    if text_ratio > bg_ratio {
        text
    } else {
        background
    }
}

fn palette_variant(tokens: &ThemeTokens, include_terminal: bool) -> serde_json::Value {
    let background = color(tokens, "background");
    let mut variant = BTreeMap::new();
    variant.insert("primary", color(tokens, "primary"));
    variant.insert("on_primary", on_color(tokens, color(tokens, "primary")));
    variant.insert("secondary", color(tokens, "secondary"));
    variant.insert("on_secondary", on_color(tokens, color(tokens, "secondary")));
    variant.insert("tertiary", color(tokens, "accent"));
    variant.insert("on_tertiary", on_color(tokens, color(tokens, "accent")));
    variant.insert("error", color(tokens, "danger"));
    variant.insert("on_error", on_color(tokens, color(tokens, "danger")));
    variant.insert("surface", color(tokens, "surface"));
    variant.insert("on_surface", color(tokens, "text"));
    variant.insert("surface_container", color(tokens, "surfaceElevated"));
    variant.insert("on_surface_variant", color(tokens, "textMuted"));
    variant.insert("outline_variant", color(tokens, "border"));
    variant.insert("hover", color(tokens, "surfaceElevated"));
    variant.insert("on_hover", color(tokens, "text"));
    let mut value = serde_json::to_value(variant).expect("palette variant serializes");
    if !include_terminal {
        return value;
    }
    // Terminal colors derived from the same tokens (adapted: SUDP has
    // no ANSI palette, so hues are approximated from semantic colors).
    value["terminal"] = serde_json::json!({
        "background": background,
        "foreground": color(tokens, "text"),
        "cursor": color(tokens, "primary"),
        "cursor_text": on_color(tokens, color(tokens, "primary")),
        "selection_bg": color(tokens, "primary"),
        "selection_fg": on_color(tokens, color(tokens, "primary")),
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
/// variant). Light tokens are specialised to dark first, so the
/// `dark` key never carries a light palette by accident.
pub fn palette_json(tokens: &ThemeTokens) -> String {
    palette_json_with_options(tokens, true)
}

/// [`palette_json`] with the Milestone H2 export options applied.
pub fn palette_json_with_options(tokens: &ThemeTokens, include_terminal: bool) -> String {
    palette_json_with_variant(tokens, include_terminal, "dark")
        .expect("dark variant always renders")
}

/// Palette JSON with an explicit variant choice (Milestone J3):
/// `dark`, `light` or `both`. The palette format's optional
/// `dark`/`light` variants are verified (see
/// `docs/adapters/noctalia-verification.md`: docs state light
/// omitted = dark serves both, and the installed 5.8.0 binary
/// expands a `--both` token map). The variant the tokens are not
/// is derived atomically from the accent hues by the core Theme
/// Engine; the source variant is exported verbatim.
pub fn palette_json_with_variant(
    tokens: &ThemeTokens,
    include_terminal: bool,
    variant_choice: &str,
) -> Result<String, ProjectError> {
    let value = match variant_choice {
        "dark" => {
            let dark = specialize_tokens(tokens, ThemeVariant::Dark)?;
            serde_json::json!({
                "version": PALETTE_FORMAT_VERSION,
                "dark": palette_variant(&dark, include_terminal),
            })
        }
        "light" => {
            let light = specialize_tokens(tokens, ThemeVariant::Light)?;
            serde_json::json!({
                "version": PALETTE_FORMAT_VERSION,
                "light": palette_variant(&light, include_terminal),
            })
        }
        "both" => {
            let pair = variant_pair(tokens)?;
            serde_json::json!({
                "version": PALETTE_FORMAT_VERSION,
                "dark": palette_variant(&pair.dark, include_terminal),
                "light": palette_variant(&pair.light, include_terminal),
            })
        }
        other => {
            return Err(ProjectError::new(
                "ADAPTER_OPTION_INVALID",
                format!("unknown palette variant {other:?} (expected dark, light or both)"),
            ))
        }
    };
    let mut text = serde_json::to_string_pretty(&value).expect("palette serializes");
    text.push('\n');
    Ok(text)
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
        CompatibilityStatus::Adapted,
        "Dark, light or both palette variants can be exported (verified palette format v2); the variant the tokens are not is derived atomically from the accent hues, not hand-tuned.",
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
                "Exports SUDP theme colors as a Noctalia custom palette (format version 2, dark/light/both variants) and generates a verified Noctalia plugin scaffold from a widget descriptor.".into(),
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
                    // Declared support is exactly the tested version
                    // (Milestone H1); widening requires verification.
                    minimum: Some(version::SUPPORTED_MIN_VERSION.into()),
                    maximum: Some(version::SUPPORTED_MAX_VERSION.into()),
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
                let detected = version::parse_noctalia_version(&text);
                let assessment = version::assess_detected_version(detected.as_deref());
                let mut details = vec![format!("noctalia --version: {text}"), assessment.message];
                if let (Some(min), Some(max)) =
                    (assessment.plugin_api_min, assessment.plugin_api_max)
                {
                    details.push(format!("verified plugin API range: {min}..={max}"));
                }
                EnvironmentInfo {
                    adapter_id: ADAPTER_ID.into(),
                    target_id: "noctalia".into(),
                    installed: Some(true),
                    version_tested: assessment.status == "tested",
                    version: detected,
                    support_status: assessment.status,
                    warning: assessment.warning,
                    details,
                }
            }
            _ => EnvironmentInfo {
                adapter_id: ADAPTER_ID.into(),
                target_id: "noctalia".into(),
                installed: Some(false),
                version: None,
                version_tested: false,
                support_status: "not-installed".into(),
                warning: Some(
                    "Noctalia was not detected; exports still plan for the tested version,                      but nothing here verifies this machine can use them."
                        .into(),
                ),
                details: vec!["noctalia binary not found in PATH".into()],
            },
        }
    }

    fn option_schema(&self) -> Option<OptionSchema> {
        Some(option_schema())
    }

    fn shell_descriptor(&self) -> Option<scarlix_core::shell::ShellDescriptor> {
        Some(shell_descriptor())
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new("theme.colors", Adapted, Some("12 SUDP colors map to the 15 palette roles; success/warning only reach terminal colors, on_* text is chosen by contrast.")),
                CapabilitySupport::new("theme.variant", Adapted, Some("Dark, light or both palette variants; the derived variant is generated atomically from the accent hues.")),
                CapabilitySupport::new("theme.typography", Unsupported, Some("A Noctalia palette file carries colors only.")),
                CapabilitySupport::new("theme.spacing", Unsupported, Some("A Noctalia palette file carries colors only.")),
                CapabilitySupport::new("theme.opacity", Unsupported, Some("Panel opacity is shell configuration, not palette data; not exported.")),
                CapabilitySupport::new("theme.blur", Unsupported, Some("Blur is shell/compositor configuration, not palette data; not exported.")),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens and palettes carry no icons.")),
                CapabilitySupport::new("widget.static", Adapted, Some("A widget descriptor becomes a bar widget entry in a generated plugin.toml scaffold (verified format, plugin_api 3); static glyph + label.")),
                CapabilitySupport::new("widget.dynamic-data", Partial, Some("Data providers are declared and reported, but the scaffold does not read them yet; no generated Luau implementation.")),
                CapabilitySupport::new("widget.refresh-control", Adapted, Some("defaultIntervalMs maps to noctalia.setUpdateInterval; minimumIntervalMs is not enforced.")),
                CapabilitySupport::new("plugin.lifecycle", Partial, Some("Scaffold generation only: ScarLiX Studio never installs, enables or executes plugins; that stays an explicit user action in Noctalia.")),
                CapabilitySupport::new("rice.bar-layout", Adapted, Some("Bar lanes, position and spacing render to the verified 5.8.0 [bar.default] table in one declarative file; live reload behavior is owner-verified only.")),
                CapabilitySupport::new("rice.desktop-widgets", Adapted, Some("Desktop/lock widget instances render to the verified schema_version 2 tables; state settings.toml overrides may win over the declarative file.")),
                CapabilitySupport::new("rice.compositor-keybinds", Unsupported, Some("Keybinds are compositor configuration; the niri adapter renders them as a KDL include file (Milestone P), Noctalia does not.")),
                CapabilitySupport::new("rice.window-rules", Unsupported, Some("Window rules are compositor configuration; rendered by the niri adapter, not by Noctalia.")),
                CapabilitySupport::new("rice.compositor-layout", Unsupported, Some("Gaps/border/focus-ring are compositor configuration; rendered by the niri adapter, not by Noctalia.")),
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
        self.plan_export_with_options(input, dest_dir, &serde_json::Map::new())
    }
}

impl NoctaliaAdapter {
    /// Plan an export with schema-driven option values (Milestone
    /// H2). Values are validated against [`option_schema`] on the
    /// backend; unknown/invalid values refuse the plan. The chosen
    /// options and provenance are recorded in the export manifest
    /// (H3 — JSON palettes cannot carry a comment header).
    pub fn plan_export_with_options(
        &self,
        input: &ProjectInput<'_>,
        dest_dir: &Path,
        option_values: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<ExportPlan, ProjectError> {
        let tokens = input.tokens.ok_or_else(|| {
            ProjectError::new(
                "ADAPTER_NO_THEME",
                "project has no theme tokens to export for Noctalia",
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
        let include_terminal = effective
            .get("palette.includeTerminalColors")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let name_override = effective
            .get("palette.name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let palette_name = palette_file_name(if name_override.is_empty() {
            &input.manifest.project.name
        } else {
            &name_override
        });
        let variant_choice = effective
            .get("palette.variant")
            .and_then(|v| v.as_str())
            .unwrap_or("both")
            .to_string();
        let palette_rel = format!("palettes/{palette_name}");
        let palette_content = palette_json_with_variant(tokens, include_terminal, &variant_choice)?;
        // H3: rendered config is validated before it can be planned.
        let rendered_issues = scarlix_adapter_sdk::validate_rendered_config(
            scarlix_adapter_sdk::ConfigFormat::Json,
            &palette_rel,
            &palette_content,
        );
        if !rendered_issues.is_empty() {
            return Err(ProjectError::invalid(rendered_issues));
        }
        let palette_hash = content_hash(&palette_content);
        let provenance =
            Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &input.manifest.project.id);
        let options_record: serde_json::Value = serde_json::from_str(
            &scarlix_adapter_sdk::render_options_json(&schema, option_values),
        )
        .expect("rendered options parse");
        let manifest_content = adapter_export_manifest_json_ext(
            input.manifest,
            ADAPTER_ID,
            ADAPTER_VERSION,
            &[(&palette_rel, &palette_hash)],
            Some(serde_json::to_value(&provenance).expect("provenance serializes")),
            Some(options_record),
        );
        let mut warnings = vec![
            format!(
                "Install manually: copy {palette_rel} to ~/.config/noctalia/palettes/ and set [theme] source = \"custom\", custom_palette = \"{}\" in ~/.config/noctalia/*.toml. ScarLiX Studio never writes into the live Noctalia configuration.",
                palette_name.trim_end_matches(".json")
            ),
            variant_warning(tokens, &variant_choice),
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

fn variant_warning(tokens: &ThemeTokens, variant_choice: &str) -> String {
    let source = tokens_variant(tokens);
    match variant_choice {
        "both" => format!(
            "Both palette variants are exported; the {} variant is yours verbatim, the other is derived atomically from its accent hues (not hand-tuned). Set [theme] mode to dark or light to use each.",
            source.as_str()
        ),
        "light" if source == ThemeVariant::Dark => {
            "A light palette variant derived atomically from your dark tokens is exported; set [theme] mode = \"light\" to use it.".into()
        }
        "dark" if source == ThemeVariant::Light => {
            "A dark palette variant derived atomically from your light tokens is exported; set [theme] mode = \"dark\" to use it.".into()
        }
        other => format!(
            "Only the {other} palette variant is exported, verbatim from your tokens."
        ),
    }
}

/// Schema-driven export options (Milestone H2). Every field maps to
/// a verified mechanism: palette file naming and terminal colors in
/// the palette JSON, the dark/light/both variant choice, and the plugin
/// API level from Milestone G/H1. Nothing here invents a Noctalia
/// setting Studio has not verified.
pub fn option_schema() -> OptionSchema {
    OptionSchema {
        adapter_id: ADAPTER_ID.into(),
        schema_version: "1.0.0".into(),
        title: "Noctalia export options".into(),
        fields: vec![
            OptionField::new(
                "palette.name",
                "Palette",
                "Palette name",
                "File name in palettes/ and the custom_palette value. Empty uses the project name.",
                OptionKind::Text,
                serde_json::json!(""),
            ),
            OptionField::new(
                "palette.includeTerminalColors",
                "Palette",
                "Include terminal colors",
                "Derive the palette terminal section from the theme tokens.",
                OptionKind::Boolean,
                serde_json::json!(true),
            ),
            OptionField::new(
                "palette.variant",
                "Palette",
                "Variant",
                "Dark, light or both palette variants (verified format v2). The variant your tokens are not is derived atomically from the accent hues.",
                OptionKind::Choice,
                serde_json::json!("both"),
            )
            .choices(&[
                ("both", "Dark + light"),
                ("dark", "Dark only"),
                ("light", "Light only"),
            ]),
            OptionField::new(
                "plugin.requiredApi",
                "Plugin",
                "Required plugin API",
                "Oldest plugin API level the generated scaffold requires. Verified range on the tested shell is 3..=63; keep the minimum unless the plugin adopts newer capabilities.",
                OptionKind::Integer,
                serde_json::json!(plugin_api::SCAFFOLD_PLUGIN_API),
            )
            .range(
                plugin_api::MIN_SUPPORTED_PLUGIN_API as f64,
                plugin_api::MAX_SUPPORTED_PLUGIN_API as f64,
                1.0,
            ),
        ],
    }
}

/// Serializable summary for docs/UI: verified target facts.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoctaliaFacts {
    pub tested_version: &'static str,
    pub supported_min_version: &'static str,
    pub supported_max_version: &'static str,
    pub palette_format_version: u32,
    pub palette_dir: &'static str,
}

pub fn facts() -> NoctaliaFacts {
    NoctaliaFacts {
        tested_version: TESTED_NOCTALIA_VERSION,
        supported_min_version: version::SUPPORTED_MIN_VERSION,
        supported_max_version: version::SUPPORTED_MAX_VERSION,
        palette_format_version: PALETTE_FORMAT_VERSION,
        palette_dir: "~/.config/noctalia/palettes/",
    }
}

/// Shell-switching descriptor (Milestone L1). Verified on the
/// installed 5.8.0 binary (`noctalia --help`, 2026-12-23): `-d` runs
/// in the background, `msg <command>` sends a command to the running
/// instance. The exact `msg` subcommands are not verified yet, so
/// action bindings stay unknown and unexecutable. Without `-d` the
/// process stays attached, giving Studio an exact PID to stop.
pub fn shell_descriptor() -> scarlix_core::shell::ShellDescriptor {
    use scarlix_core::shell::{
        ReadinessProbe, ShellAction, ShellActionBinding, ShellDescriptor, ShellRuntimeKind,
        StopStrategy,
    };
    ShellDescriptor {
        id: "noctalia".into(),
        name: "Noctalia".into(),
        adapter_id: ADAPTER_ID.into(),
        runtime: ShellRuntimeKind::NativeBinary,
        start_argv: vec!["noctalia".into()],
        stop: StopStrategy::SignalExactPid,
        readiness: ReadinessProbe::ProcessAlive,
        actions: ShellAction::all()
            .iter()
            .map(|action| {
                ShellActionBinding::unknown(
                    *action,
                    "noctalia msg <command> exists (verified in --help on 5.8.0) but this subcommand name is not verified yet",
                )
            })
            .collect(),
        compositors: vec!["niri".into()],
        notes: "Tested version 5.8.0. Palette/plugin export verified in code; live session behavior still owner-verified only.".into(),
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
    fn option_schema_is_valid_and_bounded() {
        let schema = option_schema();
        assert_eq!(schema.validate_schema(), vec![]);
        let mut bad = serde_json::Map::new();
        bad.insert("plugin.requiredApi".into(), serde_json::json!(999));
        bad.insert("palette.variant".into(), serde_json::json!("sepia"));
        let errors = schema.validate_values(&bad);
        assert_eq!(errors.len(), 2);
    }

    #[test]
    fn export_with_options_records_provenance_and_choices() {
        let (manifest, tokens) = sample();
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens),
        };
        let dest =
            std::env::temp_dir().join(format!("scarlix-noctalia-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        let mut values = serde_json::Map::new();
        values.insert("palette.name".into(), serde_json::json!("My Palette"));
        values.insert(
            "palette.includeTerminalColors".into(),
            serde_json::json!(false),
        );
        let plan = NoctaliaAdapter
            .plan_export_with_options(&input, &dest, &values)
            .unwrap();
        assert_eq!(plan.files[0].relative_path, "palettes/My-Palette.json");
        assert!(!plan.files[0].content.contains("terminal"));
        let manifest_text = &plan.files[1].content;
        assert!(manifest_text.contains("\"provenance\""));
        assert!(manifest_text.contains("palette.includeTerminalColors"));
        // Invalid option values refuse the plan.
        let mut bad = serde_json::Map::new();
        bad.insert("plugin.requiredApi".into(), serde_json::json!(1));
        assert!(NoctaliaAdapter
            .plan_export_with_options(&input, &dest, &bad)
            .is_err());
    }

    #[test]
    fn declared_support_range_is_the_tested_version() {
        let manifest = NoctaliaAdapter.manifest();
        let target = &manifest.targets[0];
        assert_eq!(target.version.minimum.as_deref(), Some("5.8.0"));
        assert_eq!(target.version.maximum.as_deref(), Some("5.8.0"));
        assert_eq!(target.version.tested, vec!["5.8.0".to_string()]);
    }

    #[test]
    fn palette_both_variants_render_dark_and_light() {
        let (_, tokens) = sample();
        let both: serde_json::Value =
            serde_json::from_str(&palette_json_with_variant(&tokens, true, "both").unwrap())
                .unwrap();
        assert_eq!(both["version"], 2);
        for variant in ["dark", "light"] {
            let roles = both[variant].as_object().unwrap();
            assert_eq!(roles.len(), 16, "{variant} roles + terminal");
            for role in ["primary", "on_primary", "surface", "on_surface", "hover"] {
                assert!(roles.contains_key(role), "{variant} missing {role}");
            }
        }
        // Dark is the source verbatim (golden fixture colors),
        // light is a real light surface with dark text.
        assert_eq!(both["dark"]["surface"], "#191E2B");
        let light_surface = both["light"]["surface"].as_str().unwrap();
        let light_text = both["light"]["on_surface"].as_str().unwrap();
        assert!(
            contrast_ratio(light_text, light_surface).unwrap() >= 7.0,
            "light text contrast"
        );
        assert_ne!(both["light"]["surface"], both["dark"]["surface"]);
        // on_primary stays readable in both variants.
        for variant in ["dark", "light"] {
            let ratio = contrast_ratio(
                both[variant]["on_primary"].as_str().unwrap(),
                both[variant]["primary"].as_str().unwrap(),
            )
            .unwrap();
            assert!(ratio >= 3.0, "{variant} on_primary ratio {ratio}");
        }
        // Light-only and invalid choices.
        let light_only: serde_json::Value =
            serde_json::from_str(&palette_json_with_variant(&tokens, false, "light").unwrap())
                .unwrap();
        assert!(light_only.get("dark").is_none());
        assert!(light_only["light"].get("terminal").is_none());
        assert_eq!(
            palette_json_with_variant(&tokens, true, "sepia")
                .unwrap_err()
                .code,
            "ADAPTER_OPTION_INVALID"
        );
    }

    #[test]
    fn export_plan_defaults_to_both_variants() {
        let (manifest, tokens) = sample();
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens),
        };
        let dest =
            std::env::temp_dir().join(format!("scarlix-noctalia-both-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        let plan = NoctaliaAdapter
            .plan_export_with_options(&input, &dest, &serde_json::Map::new())
            .unwrap();
        let palette: serde_json::Value = serde_json::from_str(&plan.files[0].content).unwrap();
        assert!(palette.get("dark").is_some() && palette.get("light").is_some());
        assert!(plan
            .warnings
            .iter()
            .any(|w| w.contains("Both palette variants")));
    }

    #[test]
    fn palette_file_name_sanitized() {
        assert_eq!(palette_file_name("Midnight"), "Midnight.json");
        assert_eq!(palette_file_name("My Theme!"), "My-Theme.json");
        assert_eq!(palette_file_name("!!!"), "ScarLiXTheme.json");
    }
}
