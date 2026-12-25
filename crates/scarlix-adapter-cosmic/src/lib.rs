//! COSMIC theme adapter (feature point 7, 2026-12-25).
//!
//! Renders the universal rice theme layer into one importable
//! ThemeBuilder `.ron` file for COSMIC 1.12.0 (Settings ->
//! Appearance -> Import; import creates a bundle without
//! activating it). Evidence: libcosmic/cosmic-settings 1.12.0
//! sources and shipped defaults on the target machine.
//! Theme/Builder config is v2 in 1.12; live key files are
//! never written (partial writes and stale Builder risk).
//!
//! Safety: Studio exports the key files into a chosen directory
//! and never writes into the live `~/.config/cosmic/`. Installing
//! is a manual copy of the generated directory; the user's other
//! COSMIC config (panel, shortcuts, window rules) is untouched.
//! Only keys whose shape was verified from the shipped defaults
//! are generated; palette/icon/font keys are not guessed.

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
use scarlix_core::palette::{tokens_variant, ThemeVariant};
use scarlix_core::rice::RiceProject;
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::ProjectError;

pub const ADAPTER_ID: &str = "scarlix.cosmic";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const TESTED_COSMIC_VERSION: &str = "1.12.0";

fn rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let hex = hex.strip_prefix('#')?;
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| {
        u8::from_str_radix(&hex[i..i + 2], 16)
            .ok()
            .map(|n| n as f64 / 255.0)
    };
    Some((v(0)?, v(2)?, v(4)?))
}

fn num(v: f64) -> String {
    let mut text = format!("{v:.7}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.push('0');
    }
    text
}

fn token<'a>(rice: &'a RiceProject, name: &str, fallback: &'a str) -> &'a str {
    rice.theme
        .tokens
        .colors
        .get(name)
        .map(String::as_str)
        .filter(|v| rgb(v).is_some())
        .unwrap_or(fallback)
}

fn hex_rgba(hex: &str) -> String {
    match rgb(hex) {
        Some((r, g, b)) => format!(
            "#{:02X}{:02X}{:02X}FF",
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8
        ),
        None => "#000000FF".into(),
    }
}

fn mix(a: &str, b: &str, t: f64) -> String {
    let (ar, ag, ab) = rgb(a).unwrap_or((0.0, 0.0, 0.0));
    let (br, bg, bb) = rgb(b).unwrap_or((1.0, 1.0, 1.0));
    let m = |x: f64, y: f64| ((x + (y - x) * t) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}FF", m(ar, br), m(ag, bg), m(ab, bb))
}

pub const THEME_RON_PATH: &str = "cosmic/scarlix-theme.ron";

/// One importable ThemeBuilder `.ron` file (COSMIC Settings ->
/// Appearance -> Import). Research 2026-12-25 (libcosmic master,
/// cosmic-settings 1.12.0): Theme/Builder config is v2 in 1.12,
/// writing live Builder key files is unsafe (partial writes,
/// stale Builder, broken RON breaks loading), and the GUI import
/// creates a bundle without activating it. Palette neutrals are
/// interpolated background -> text; accents come from tokens.
pub fn render_cosmic_theme_ron(rice: &RiceProject) -> String {
    let dark = tokens_variant(&rice.theme.tokens) == ThemeVariant::Dark;
    let variant = if dark { "Dark" } else { "Light" };
    let bg = token(rice, "background", "#10131a");
    let text = token(rice, "text", "#e8ecf4");
    let neutral = |i: usize| mix(bg, text, i as f64 / 10.0);
    let accent = hex_rgba(token(rice, "accent", "#7ee0c3"));
    let primary = hex_rgba(token(rice, "primary", "#8ab4ff"));
    let secondary = hex_rgba(token(rice, "secondary", "#c4a7e7"));
    let success = hex_rgba(token(rice, "success", "#7ee0a3"));
    let warning = hex_rgba(token(rice, "warning", "#ffd479"));
    let danger = hex_rgba(token(rice, "danger", "#ff8a8a"));
    let radius = rice
        .theme
        .tokens
        .shape
        .as_ref()
        .and_then(|s| s.radius_medium)
        .unwrap_or(16.0)
        .clamp(0.0, 64.0);
    let r = |scale: f64| {
        let v = num((radius * scale).clamp(0.0, 160.0));
        format!("({v}, {v}, {v}, {v})")
    };
    let gaps = rice.compositor.gaps.round().clamp(0.0, 64.0) as i64;
    let frosted = rice
        .theme
        .tokens
        .effects
        .as_ref()
        .and_then(|e| e.blur_intent)
        .map(|b| b > 0.0)
        .unwrap_or(false);
    format!(
        "(\n    palette: {variant}((\n        name: \"ScarLiX Studio\",\n        bright_red: \"{danger}\", bright_green: \"{success}\", bright_orange: \"{warning}\",\n        gray_1: \"{}\", gray_2: \"{}\",\n        neutral_0: \"{}\", neutral_1: \"{}\", neutral_2: \"{}\", neutral_3: \"{}\", neutral_4: \"{}\", neutral_5: \"{}\", neutral_6: \"{}\", neutral_7: \"{}\", neutral_8: \"{}\", neutral_9: \"{}\", neutral_10: \"{}\",\n        accent_blue: \"{primary}\", accent_indigo: \"{primary}\", accent_purple: \"{secondary}\", accent_pink: \"{secondary}\", accent_red: \"{danger}\", accent_orange: \"{warning}\", accent_yellow: \"{warning}\", accent_green: \"{success}\", accent_warm_grey: \"{}\",\n        ext_warm_grey: \"{}\", ext_orange: \"{warning}\", ext_yellow: \"{warning}\", ext_blue: \"{accent}\", ext_purple: \"{secondary}\", ext_pink: \"{danger}\", ext_indigo: \"{primary}\",\n    )),\n    spacing: (space_none: 0, space_xxxs: 4, space_xxs: 8, space_xs: 12, space_s: 16, space_m: 24, space_l: 32, space_xl: 48, space_xxl: 64, space_xxxl: 128),\n    corner_radii: (radius_0: (0.0, 0.0, 0.0, 0.0), radius_xs: {}, radius_s: {}, radius_m: {}, radius_l: {}, radius_xl: (160.0, 160.0, 160.0, 160.0)),\n    neutral_tint: Some(\"{}\"),\n    bg_color: Some(\"{}\"),\n    primary_container_bg: Some(\"{}\"),\n    secondary_container_bg: Some(\"{}\"),\n    text_tint: Some(\"{}\"),\n    accent: Some(\"{accent}\"),\n    success: Some(\"{success}\"),\n    warning: Some(\"{warning}\"),\n    destructive: Some(\"{danger}\"),\n    gaps: (0, {gaps}),\n    active_hint: 3,\n    window_hint: None,\n    frosted: {frosted},\n)\n",
        neutral(1),
        neutral(2),
        neutral(0),
        neutral(1),
        neutral(2),
        neutral(3),
        neutral(4),
        neutral(5),
        neutral(6),
        neutral(7),
        neutral(8),
        neutral(9),
        neutral(10),
        neutral(6),
        neutral(5),
        r(0.25),
        r(0.5),
        r(1.0),
        r(2.0),
        hex_rgba(token(rice, "surface", "#171b24")),
        hex_rgba(bg),
        hex_rgba(token(rice, "surfaceElevated", "#1f2531")),
        hex_rgba(token(rice, "surface", "#171b24")),
        hex_rgba(text),
    )
}

pub fn plan_cosmic_rice_export(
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
    let generated = vec![(THEME_RON_PATH.to_string(), render_cosmic_theme_ron(rice))];
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let mut manifest_files: Vec<(&str, String)> = generated
        .iter()
        .map(|(path, content)| (path.as_str(), content_hash(content)))
        .collect();
    manifest_files.push((scarlix_core::rice::RICE_PATH, content_hash(&rice_content)));
    let manifest_refs: Vec<(&str, &str)> = manifest_files
        .iter()
        .map(|(p, h)| (*p, h.as_str()))
        .collect();
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &manifest_refs,
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    let dark = tokens_variant(&rice.theme.tokens) == ThemeVariant::Dark;
    let _ = dark;
    let mut warnings = vec![format!(
        "Import manually: COSMIC Settings -> Desktop -> Appearance -> Import -> {THEME_RON_PATH}. Import creates a bundle without activating it; activation is your click. Studio never writes into the live COSMIC configuration. ThemeBuilder RON shape verified from libcosmic/cosmic-settings {TESTED_COSMIC_VERSION} sources; live import is owner-verified only. Interface keys (gaps/frosted/spacing) may be preserved from the live theme on GUI import."
    )];
    warnings.push(
        "Theme layer only (partial): panel/dock layout, shortcuts and window rules are not generated; they stay in rice/rice.json for other targets.".into(),
    );
    let mut files = Vec::new();
    for (path, content) in generated {
        files.push(plan_file(dest_dir, &path, content, None, &mut warnings)?);
    }
    files.push(plan_file(
        dest_dir,
        scarlix_core::rice::RICE_PATH,
        rice_content,
        None,
        &mut warnings,
    )?);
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
        project_id: manifest.project.id.clone(),
        project_name: manifest.project.name.clone(),
        project_version: manifest.project.version.clone(),
        format_version: manifest.format_version.clone(),
        dest_dir: dest_dir.display().to_string(),
        files,
        warnings,
    })
}

pub struct CosmicAdapter;

fn binary_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

impl DesktopAdapter for CosmicAdapter {
    fn manifest(&self) -> AdapterManifest {
        AdapterManifest {
            manifest_version: "1.0.0".into(),
            id: ADAPTER_ID.into(),
            name: "COSMIC Adapter".into(),
            version: ADAPTER_VERSION.into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            description: format!(
                "Exports an importable COSMIC ThemeBuilder .ron theme from a universal rice. Tested format: COSMIC {TESTED_COSMIC_VERSION}."
            ),
            license: "MIT".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "cosmic".into(),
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
                id: "cosmic".into(),
                version: TargetVersion {
                    minimum: None,
                    maximum: None,
                    tested: vec![TESTED_COSMIC_VERSION.into()],
                },
            }],
            permissions: vec!["desktop.target.detect".into()],
        }
    }

    fn detect_environment(&self) -> EnvironmentInfo {
        let installed = binary_in_path("cosmic-settings");
        EnvironmentInfo {
            adapter_id: ADAPTER_ID.into(),
            target_id: "cosmic".into(),
            installed: Some(installed),
            version: None,
            version_tested: false,
            support_status: if installed { "partial" } else { "not-installed" }.into(),
            warning: Some(format!(
                "ThemeBuilder .ron shape verified from COSMIC {TESTED_COSMIC_VERSION} sources; live import owner-verified only."
            )),
            details: vec![if installed {
                "cosmic-settings binary found in PATH".into()
            } else {
                "cosmic-settings binary not found in PATH".into()
            }],
        }
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new("theme.colors", Adapted, Some("Palette, accent/background/tints/success/warning/destructive in the ThemeBuilder .ron.")),
                CapabilitySupport::new("theme.variant", Adapted, Some("Dark/Light Builder chosen from token variant; mode switch itself is not written.")),
                CapabilitySupport::new("theme.spacing", Adapted, Some("Gaps key from the compositor layer; spacing scale not generated.")),
                CapabilitySupport::new("theme.blur", Adapted, Some("is_frosted from blur intent.")),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens.")),
                CapabilitySupport::new("rice.bar-layout", Unsupported, Some("COSMIC panel layout is not generated (theme layer only).")),
                CapabilitySupport::new("rice.desktop-widgets", Unsupported, Some("COSMIC has no desktop widget layer in this adapter.")),
                CapabilitySupport::new("rice.compositor-keybinds", Unsupported, Some("COSMIC shortcuts are not generated yet.")),
                CapabilitySupport::new("preview.live", Unsupported, Some("No live preview.")),
                CapabilitySupport::new("install.user-scope", Adapted, Some("Manual import via COSMIC Settings; Studio never writes live config.")),
            ],
        }
    }

    fn validate_project(&self, _input: &ProjectInput<'_>) -> CompatibilityReport {
        CompatibilityReport {
            adapter_id: ADAPTER_ID.into(),
            target_id: "cosmic".into(),
            target_version: Some(TESTED_COSMIC_VERSION.into()),
            findings: vec![CompatibilityFinding::new(
                "cosmic.theme.builder",
                "theme",
                CompatibilityStatus::Adapted,
                "ThemeBuilder .ron verified from COSMIC 1.12.0 sources; panel/shortcuts not generated.",
            )],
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
                "project has no theme tokens to export for COSMIC",
            )
        })?;
        let rice = scarlix_core::rice::rice_from_template(
            "cozy-top",
            &input.manifest.project.name,
            tokens.clone(),
        )?;
        plan_cosmic_rice_export(input.manifest, &rice, dest_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_core::rice::rice_from_template;
    use scarlix_core::ThemeTokens;

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(
            r##"{"schemaVersion":"1.0.0","colors":{"background":"#10131a","surface":"#171b24","surfaceElevated":"#1f2531","primary":"#8ab4ff","secondary":"#c4a7e7","accent":"#7ee0c3","text":"#e8ecf4","textMuted":"#9aa4b5","border":"#2a3040","success":"#7ee0a3","warning":"#ffd479","danger":"#ff8a8a"}}"##,
        )
        .unwrap()
    }

    #[test]
    fn theme_ron_matches_themebuilder_shape() {
        let rice = rice_from_template("cozy-top", "Test", tokens()).unwrap();
        let ron = render_cosmic_theme_ron(&rice);
        assert!(ron.contains("palette: Dark(("));
        assert!(ron.contains("neutral_10:"));
        assert!(ron.contains("accent: Some(\"#7EE0C3FF\")"));
        assert!(ron.contains("corner_radii:"));
        assert!(ron.contains("gaps: (0, "));
    }

    #[test]
    fn plan_export_writes_builder_files() {
        let manifest = scarlix_core::ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.0.0","project":{"id":"org.example.rice","name":"Rice","version":"1.0.0","type":"rice"}}"#,
        )
        .unwrap();
        let rice = rice_from_template("cozy-top", "Test", tokens()).unwrap();
        let dest = std::env::temp_dir().join(format!("scarlix-cosmic-{}", std::process::id()));
        let plan = plan_cosmic_rice_export(&manifest, &rice, &dest).unwrap();
        assert!(plan.files.iter().any(|f| f.relative_path == THEME_RON_PATH));
        assert!(plan.warnings.iter().any(|w| w.contains("Import manually")));
    }
}
