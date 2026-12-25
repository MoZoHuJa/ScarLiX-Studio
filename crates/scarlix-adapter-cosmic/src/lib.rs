//! COSMIC theme adapter (feature point 7, 2026-12-25).
//!
//! Renders the universal rice theme layer into cosmic-config
//! ThemeBuilder key files (RON, one file per key) for the
//! installed COSMIC 1.12.0: `com.system76.CosmicTheme.Dark.Builder/v1/*`
//! or the Light equivalent, chosen from the token variant.
//! Evidence: shipped defaults under `/usr/share/cosmic/` on the
//! target machine (cosmic-settings 1.12.0) and the libcosmic
//! `ThemeBuilder` API. Support is claimed for COSMIC 1.12.0 /
//! config v1 only; upstream already uses v2 key directories in
//! newer releases, so the capability matrix pins the version.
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

fn builder_id(dark: bool) -> &'static str {
    if dark {
        "com.system76.CosmicTheme.Dark.Builder"
    } else {
        "com.system76.CosmicTheme.Light.Builder"
    }
}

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

/// `Some((red: …, green: …, blue: …))` — the shipped Builder
/// shape for accent (no alpha).
fn ron_rgb(hex: &str) -> Option<String> {
    let (r, g, b) = rgb(hex)?;
    Some(format!(
        "Some((\n    red: {},\n    green: {},\n    blue: {},\n))\n",
        num(r),
        num(g),
        num(b)
    ))
}

/// `Some((red: …, green: …, blue: …, alpha: 1.0))` — bg_color shape.
fn ron_rgba(hex: &str) -> Option<String> {
    let (r, g, b) = rgb(hex)?;
    Some(format!(
        "Some((\n    red: {},\n    green: {},\n    blue: {},\n    alpha: 1.0,\n))\n",
        num(r),
        num(g),
        num(b)
    ))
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

/// Generated ThemeBuilder key files as (relative path, content).
/// Only verified key shapes from the shipped 1.12.0 defaults.
pub fn render_cosmic_builder(rice: &RiceProject) -> Vec<(String, String)> {
    let dark = tokens_variant(&rice.theme.tokens) == ThemeVariant::Dark;
    let base = format!("cosmic/{}/v1", builder_id(dark));
    let mut files = Vec::new();
    let mut push = |key: &str, content: String| files.push((format!("{base}/{key}"), content));
    if let Some(v) = ron_rgb(token(rice, "accent", "#7ee0c3")) {
        push("accent", v);
    }
    if let Some(v) = ron_rgba(token(rice, "background", "#10131a")) {
        push("bg_color", v);
    }
    if let Some(v) = ron_rgb(token(rice, "surface", "#171b24")) {
        push("neutral_tint", v);
    }
    if let Some(v) = ron_rgb(token(rice, "text", "#e8ecf4")) {
        push("text_tint", v);
    }
    if let Some(v) = ron_rgb(token(rice, "success", "#7ee0a3")) {
        push("success", v);
    }
    if let Some(v) = ron_rgb(token(rice, "warning", "#ffd479")) {
        push("warning", v);
    }
    if let Some(v) = ron_rgb(token(rice, "danger", "#ff8a8a")) {
        push("destructive", v);
    }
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
    push(
        "corner_radii",
        format!(
            "(\n    radius_0: (0.0, 0.0, 0.0, 0.0),\n    radius_xs: {},\n    radius_s: {},\n    radius_m: {},\n    radius_l: {},\n    radius_xl: (160.0, 160.0, 160.0, 160.0),\n)\n",
            r(0.25),
            r(0.5),
            r(1.0),
            r(2.0)
        ),
    );
    let gaps = rice.compositor.gaps.round().clamp(0.0, 64.0) as i64;
    push("gaps", format!("(0, {gaps})\n"));
    let frosted = rice
        .theme
        .tokens
        .effects
        .as_ref()
        .and_then(|e| e.blur_intent)
        .map(|b| b > 0.0)
        .unwrap_or(false);
    push("is_frosted", format!("{frosted}\n"));
    files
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
    let generated = render_cosmic_builder(rice);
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
    let mut warnings = vec![format!(
        "Install manually: copy cosmic/{}/ into ~/.config/cosmic/ (keep your previous directory to revert). Studio never writes into the live COSMIC configuration. Key shapes verified against COSMIC {TESTED_COSMIC_VERSION} shipped defaults (config v1); newer COSMIC uses v2 key directories. Live rendering is owner-verified only.",
        builder_id(dark)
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
                "Exports cosmic-config ThemeBuilder RON key files from a universal rice (verified key shapes only). Tested format: COSMIC {TESTED_COSMIC_VERSION} config v1."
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
                "ThemeBuilder key shapes verified against COSMIC {TESTED_COSMIC_VERSION} shipped defaults; live rendering owner-verified only."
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
                CapabilitySupport::new("theme.colors", Adapted, Some("Accent/background/tints/success/warning/destructive as ThemeBuilder RON keys.")),
                CapabilitySupport::new("theme.variant", Adapted, Some("Dark/Light Builder chosen from token variant; mode switch itself is not written.")),
                CapabilitySupport::new("theme.spacing", Adapted, Some("Gaps key from the compositor layer; spacing scale not generated.")),
                CapabilitySupport::new("theme.blur", Adapted, Some("is_frosted from blur intent.")),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens.")),
                CapabilitySupport::new("rice.bar-layout", Unsupported, Some("COSMIC panel layout is not generated (theme layer only).")),
                CapabilitySupport::new("rice.desktop-widgets", Unsupported, Some("COSMIC has no desktop widget layer in this adapter.")),
                CapabilitySupport::new("rice.compositor-keybinds", Unsupported, Some("COSMIC shortcuts are not generated yet.")),
                CapabilitySupport::new("preview.live", Unsupported, Some("No live preview.")),
                CapabilitySupport::new("install.user-scope", Adapted, Some("Manual copy into ~/.config/cosmic/; Studio never writes live config.")),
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
                "ThemeBuilder RON key files verified against COSMIC 1.12.0 shipped defaults (config v1); panel/shortcuts not generated.",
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
    fn builder_keys_match_shipped_shapes() {
        let rice = rice_from_template("cozy-top", "Test", tokens()).unwrap();
        let files = render_cosmic_builder(&rice);
        let get = |key: &str| {
            files
                .iter()
                .find(|(p, _)| p.ends_with(&format!("/{key}")))
                .map(|(_, c)| c.clone())
                .unwrap_or_else(|| panic!("missing {key}"))
        };
        assert!(files[0]
            .0
            .starts_with("cosmic/com.system76.CosmicTheme.Dark.Builder/v1/"));
        assert!(get("accent").starts_with("Some((\n    red:"));
        assert!(get("bg_color").contains("alpha: 1.0"));
        assert!(get("corner_radii").contains("radius_m:"));
        assert!(get("gaps").starts_with("(0, "));
        assert_eq!(get("is_frosted").trim(), "false");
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
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path.ends_with("/accent")));
        assert!(plan.warnings.iter().any(|w| w.contains("Install manually")));
    }
}
