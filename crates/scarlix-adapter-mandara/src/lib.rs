//! Built-in Mandara adapter (Milestone X).
//!
//! Mandara (theHamdiz/mandara) is GPL-3.0-or-later: only the
//! documented config *format* is used here, never upstream code
//! or assets. Verified from the official docs (mandara.sh,
//! read 2026-12-28; see `docs/adapters/mandara-verification.md`):
//!
//! - Main config `~/.config/mandara/config.toml`, watched live;
//!   Mandara rewrites it on save (comments are not preserved),
//!   so Studio exports a **merge fragment**, never a whole
//!   config replacement.
//! - Bars live in `[bars]` + `[bars.<id>]` (the legacy `[bar]`
//!   table is migrated upstream and never written). Verified
//!   bar keys used here: `name`, `position`
//!   (top|bottom|left|right), `height` (up to 60),
//!   `left`/`center`/`right` plugin-id lists, `opacity`,
//!   `panel_radius`, `item_capsules`.
//! - `[style]` component designs with verified value sets
//!   (`button_design` incl. `glass`, `surface_corners`,
//!   `radius_scale`), `[typography] ui_font`.
//! - Desktop widgets `[[desktop.widgets.items]]` with `id`,
//!   `kind`, `[desktop.widgets.items.place]` (`anchor`, `x`,
//!   `y` as -1..1 display fractions, `opacity`, `rotation`).
//!   Only kinds verified in the docs are mapped; the rest are
//!   omitted with a warning, never guessed.
//!
//! Not generated (serialization unknown from docs):
//! `theme.source` / `theme.mode` (palette is seed-generated
//! upstream, not a hex list), `bar.style`, look `[[widgets]]`,
//! profiles. Theme colours therefore degrade to the rice file
//! plus a named warning; no Mandara version is claimed tested.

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
use scarlix_core::rice::{BarItem, RiceProject, WidgetAnchor};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::ProjectError;

pub const ADAPTER_ID: &str = "scarlix.mandara";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const FRAGMENT_PATH: &str = "mandara/config-fragment.toml";
pub const MANDARA_DOCS: &str = "mandara.sh docs (read 2026-12-28)";

/// Bar plugin ids verified in the official docs examples.
/// Studio kinds without a verified Mandara id are omitted.
fn bar_plugin_id(kind: &str) -> Option<&'static str> {
    match kind {
        "clock" => Some("clock"),
        "sysmon" | "cpu" | "ram" | "system-monitor" => Some("resources"),
        "network" => Some("net-speed"),
        "workspaces" | "taskbar" => Some("taskbar"),
        _ => None,
    }
}

/// Desktop widget kinds verified in the official docs.
fn desktop_widget_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "clock" => Some("clock"),
        "weather" => Some("weather"),
        "media" | "now-playing" => Some("media"),
        "calendar" => Some("date"),
        "sysmon" | "system-monitor" => Some("monitor"),
        "todo" => Some("todo"),
        "note" => Some("note"),
        "visualizer" | "cava" => Some("visualizer"),
        _ => None,
    }
}

fn anchor_name(anchor: WidgetAnchor) -> &'static str {
    match anchor {
        WidgetAnchor::TopLeft => "top-left",
        WidgetAnchor::TopCenter => "top",
        WidgetAnchor::TopRight => "top-right",
        WidgetAnchor::CenterLeft => "left",
        WidgetAnchor::Center => "center",
        WidgetAnchor::CenterRight => "right",
        WidgetAnchor::BottomLeft => "bottom-left",
        WidgetAnchor::BottomCenter => "bottom",
        WidgetAnchor::BottomRight => "bottom-right",
    }
}

fn toml_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn id_list(items: &[BarItem], omitted: &mut Vec<String>) -> String {
    let mut ids: Vec<&str> = Vec::new();
    for item in items.iter().filter(|i| i.enabled) {
        match bar_plugin_id(&item.kind) {
            Some(id) => {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            None => omitted.push(item.kind.clone()),
        }
    }
    let rendered: Vec<String> = ids.iter().map(|id| toml_string(id)).collect();
    format!("[{}]", rendered.join(", "))
}

/// Render the merge fragment. Returns (toml, warnings).
pub fn render_mandara_fragment(rice: &RiceProject) -> (String, Vec<String>) {
    let mut warnings = Vec::new();
    let mut omitted: Vec<String> = Vec::new();
    let bar = &rice.shell.bar;
    let height = bar.thickness.round().clamp(1.0, 60.0) as i64;
    let mut out = String::new();
    out.push_str("# ScarLiX Studio merge fragment for Mandara.\n");
    out.push_str("# Merge into ~/.config/mandara/config.toml by hand;\n");
    out.push_str("# Mandara rewrites that file on save (comments are dropped).\n");
    out.push_str("# Format: official Mandara docs, verified keys only (partial).\n\n");
    out.push_str("[bars]\norder = [\"main\"]\n\n");
    out.push_str("[bars.main]\n");
    out.push_str(&format!("name = {}\n", toml_string(&rice.name)));
    out.push_str(&format!(
        "position = {}\n",
        toml_string(bar.position.as_str())
    ));
    out.push_str(&format!("height = {height}\n"));
    let opacity = bar.background_opacity.clamp(0.0, 1.0);
    out.push_str(&format!("opacity = {opacity:.2}\n"));
    out.push_str(&format!(
        "panel_radius = {:.0}\n",
        bar.radius.clamp(0.0, 64.0)
    ));
    if bar.capsule {
        out.push_str("item_capsules = true\n");
    }
    out.push_str(&format!("left = {}\n", id_list(&bar.start, &mut omitted)));
    out.push_str(&format!(
        "center = {}\n",
        id_list(&bar.center, &mut omitted)
    ));
    out.push_str(&format!("right = {}\n", id_list(&bar.end, &mut omitted)));
    out.push('\n');

    // Style: glass material maps to the verified `glass` button
    // design; radius scale is a plain verified key.
    out.push_str("[style]\n");
    if rice.material.is_some() {
        out.push_str("button_design = \"glass\"\n");
    }
    out.push_str("surface_corners = \"rounded\"\n\n");

    if let Some(font) = rice
        .apps
        .font_family
        .as_deref()
        .filter(|f| !f.trim().is_empty())
    {
        out.push_str("[typography]\n");
        out.push_str(&format!("ui_font = {}\n\n", toml_string(font)));
    }

    let mut widget_omitted: Vec<String> = Vec::new();
    for widget in rice.shell.desktop_widgets.iter().filter(|w| w.enabled) {
        let Some(kind) = desktop_widget_kind(&widget.kind) else {
            widget_omitted.push(widget.kind.clone());
            continue;
        };
        out.push_str("[[desktop.widgets.items]]\n");
        out.push_str(&format!("id = {}\n", toml_string(&widget.id)));
        out.push_str(&format!("kind = {}\n\n", toml_string(kind)));
        out.push_str("[desktop.widgets.items.place]\n");
        out.push_str(&format!(
            "anchor = {}\n",
            toml_string(anchor_name(widget.anchor))
        ));
        // Rice cx/cy are plate fractions 0..1; Mandara place x/y
        // are -1..1 display fractions.
        let x = (widget.cx * 2.0 - 1.0).clamp(-1.0, 1.0);
        let y = (widget.cy * 2.0 - 1.0).clamp(-1.0, 1.0);
        out.push_str(&format!("x = {x:.3}\n"));
        out.push_str(&format!("y = {y:.3}\n"));
        if widget.rotation_degrees != 0.0 {
            out.push_str(&format!(
                "rotation = {:.1}\n",
                widget.rotation_degrees.clamp(-180.0, 180.0)
            ));
        }
        out.push('\n');
    }

    omitted.sort();
    omitted.dedup();
    if !omitted.is_empty() {
        warnings.push(format!(
            "Bar kinds without a verified Mandara plugin id were omitted: {}. They stay in rice/rice.json.",
            omitted.join(", ")
        ));
    }
    widget_omitted.sort();
    widget_omitted.dedup();
    if !widget_omitted.is_empty() {
        warnings.push(format!(
            "Desktop widget kinds without a verified Mandara kind were omitted: {}.",
            widget_omitted.join(", ")
        ));
    }
    warnings.push(
        "Theme colours are not exported: Mandara palettes are seed-generated and the theme.source/theme.mode serialization is undocumented, so Studio does not guess it. Pick a built-in Look or wallpaper colours in Mandara; exact tokens stay in rice/rice.json."
            .into(),
    );
    (out, warnings)
}

pub fn plan_mandara_rice_export(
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
    let (fragment, mut warnings) = render_mandara_fragment(rice);
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &[
            (FRAGMENT_PATH, &content_hash(&fragment)),
            (scarlix_core::rice::RICE_PATH, &content_hash(&rice_content)),
        ],
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    warnings.insert(
        0,
        format!(
            "Install manually: merge {FRAGMENT_PATH} into ~/.config/mandara/config.toml (Mandara watches it live and rewrites it on save; keep a backup, deleting the merged tables rolls back). Studio never writes into the live Mandara configuration. Format from {MANDARA_DOCS}; no Mandara version is tested and live rendering is owner-verified only."
        ),
    );
    let files = vec![
        plan_file(dest_dir, FRAGMENT_PATH, fragment, None, &mut warnings)?,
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

pub struct MandaraAdapter;

fn binary_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

impl DesktopAdapter for MandaraAdapter {
    fn manifest(&self) -> AdapterManifest {
        AdapterManifest {
            manifest_version: "1.0.0".into(),
            id: ADAPTER_ID.into(),
            name: "Mandara Adapter".into(),
            version: ADAPTER_VERSION.into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            description:
                "TOML merge fragment ([bars], [style], [typography], desktop widgets) from the verified documented format only (partial). Theme seed serialization is undocumented and never guessed; no version tested."
                    .into(),
            license: "MIT".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "mandara".into(),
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
                id: "mandara".into(),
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
        let installed = binary_in_path("mandara");
        EnvironmentInfo {
            adapter_id: ADAPTER_ID.into(),
            target_id: "mandara".into(),
            installed: Some(installed),
            version: None,
            version_tested: false,
            support_status: if installed { "unknown" } else { "not-installed" }.into(),
            warning: Some(
                "No Mandara version is tested by Studio yet; only the documented TOML format is generated."
                    .into(),
            ),
            details: vec![if installed {
                "mandara binary found in PATH (version not verified)".into()
            } else {
                "mandara binary not found in PATH".into()
            }],
        }
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        let unknown = |id: &str, note: &str| CapabilitySupport::new(id, Unknown, Some(note));
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new("theme.colors", Partial, Some("Palette is seed-generated upstream; theme.source serialization undocumented, never guessed. Colours stay in the rice.")),
                unknown("theme.typography", "typography.ui_font is documented and exported; full typography schema unverified."),
                unknown("theme.spacing", "Spacing keys unverified."),
                CapabilitySupport::new("theme.opacity", Partial, Some("Bar opacity is a documented key and exported.")),
                unknown("theme.blur", "Bar blur key exists upstream; its type/range is undocumented, so it is not generated."),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens.")),
                unknown("widget.static", "Desktop widget kinds are documented; per-kind schemas are not, so only id/kind/place export."),
                unknown("plugin.lifecycle", "Mandara plugins exist upstream; format unverified here, Studio installs nothing."),
                CapabilitySupport::new("rice.bar-layout", Partial, Some("[bars.main] position/height/opacity/radius and verified plugin ids only; unmapped kinds omitted with a warning.")),
                CapabilitySupport::new("rice.desktop-widgets", Partial, Some("[[desktop.widgets.items]] id/kind/place for verified kinds only.")),
                CapabilitySupport::new("rice.compositor-keybinds", Unsupported, Some("Keybinds belong to the compositor layer.")),
                CapabilitySupport::new("rice.window-rules", Unsupported, Some("Window rules belong to the compositor layer.")),
                CapabilitySupport::new("rice.compositor-layout", Unsupported, Some("Compositor layout belongs to the compositor layer.")),
                CapabilitySupport::new("preview.live", Unsupported, Some("No live preview.")),
                unknown("install.user-scope", "Merge is manual; Studio writes nothing into the live config."),
            ],
        }
    }

    fn validate_project(&self, _input: &ProjectInput<'_>) -> CompatibilityReport {
        CompatibilityReport {
            adapter_id: ADAPTER_ID.into(),
            target_id: "mandara".into(),
            target_version: None,
            findings: vec![
                CompatibilityFinding::new(
                    "mandara.format.partial",
                    "theme",
                    CompatibilityStatus::Partial,
                    "Documented TOML surface ([bars], [style], [typography], desktop widgets) is generated as a merge fragment; theme seed serialization is undocumented and never guessed.",
                ),
                CompatibilityFinding::new(
                    "mandara.version.unknown",
                    "target.version",
                    CompatibilityStatus::Unknown,
                    "No Mandara version has been tested by Studio (not installed on the development machine).",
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
                "project has no theme tokens to export for Mandara",
            )
        })?;
        let rice = scarlix_core::rice::rice_from_template(
            "cozy-top",
            &input.manifest.project.name,
            tokens.clone(),
        )?;
        plan_mandara_rice_export(input.manifest, &rice, dest_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_core::{ProjectManifest, ThemeTokens};

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(
            r##"{"schemaVersion":"1.0.0","colors":{"background":"#10131a","surface":"#171b24","surfaceElevated":"#1f2531","primary":"#8ab4ff","secondary":"#c4a7e7","accent":"#7ee0c3","text":"#e8ecf4","textMuted":"#9aa4b5","border":"#2a3040","success":"#7ee0a3","warning":"#ffd479","danger":"#ff8a8a"}}"##,
        )
        .unwrap()
    }

    #[test]
    fn fragment_uses_only_verified_surface() {
        let rice = scarlix_core::rice::rice_from_template("cozy-top", "Test", tokens()).unwrap();
        let (toml, warnings) = render_mandara_fragment(&rice);
        assert!(toml.contains("[bars]\norder = [\"main\"]"));
        assert!(toml.contains("[bars.main]"));
        assert!(
            !toml.contains("\n[bar]\n"),
            "legacy [bar] must never be written"
        );
        assert!(!toml.contains("theme.source"));
        assert!(!toml.contains("bar.style") && !toml.contains("\nstyle ="));
        assert!(warnings.iter().any(|w| w.contains("Theme colours")));
    }

    #[test]
    fn contract_checks_pass() {
        let manifest = ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.0.0","project":{"id":"org.example.midnight-theme","name":"Midnight","version":"1.0.0","type":"theme"}}"#,
        )
        .unwrap();
        let adapter = MandaraAdapter;
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens()),
        };
        let dest = std::env::temp_dir().join(format!("scarlix-mandara-{}", std::process::id()));
        let failures = scarlix_adapter_sdk::contract::run_contract_checks(&adapter, &input, &dest);
        assert!(failures.is_empty(), "{failures:?}");
        let plan = adapter.plan_export(&input, &dest).unwrap();
        assert!(plan.files.iter().any(|f| f.relative_path == FRAGMENT_PATH));
        assert!(adapter.manifest().targets[0].version.tested.is_empty());
    }
}
