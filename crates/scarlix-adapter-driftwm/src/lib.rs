//! Built-in driftwm adapter (Milestone X).
//!
//! driftwm (malbiruk/driftwm) is a GPL-3.0-or-later infinite-
//! canvas Wayland compositor: only the documented config
//! *format* is used here, never upstream code or assets.
//! Verified from `config.reference.toml` + `docs/` on main
//! 0.24.0 (read 2026-12-28; see
//! `docs/adapters/driftwm-verification.md`):
//!
//! - Config `~/.config/driftwm/config.toml` (TOML, one file,
//!   no include key, no schema-version key). A typo'd key name
//!   rejects the whole file, so the generator writes only
//!   whitelisted verified keys. Top-level keys (`mod_key`,
//!   `autostart`, …) must precede the first `[section]`.
//!   Validate with `driftwm --check-config`; reload is
//!   automatic on save.
//! - `[canvas] size`, `[zoom] min/max/step`, `[snap] gap`
//!   (gaps live in snap, not a general section),
//!   `[decorations]` (corner_radius, border_width,
//!   border_color_focused, bg/fg_color, opacity, blur),
//!   `[effects] blur_radius`, `[background] type`,
//!   `[keybindings] "mod+key" = "action"`,
//!   `[[window_rules]]` with `app_id`/`title` matchers.
//! - Layer-shell shells (Noctalia named in docs) run above it
//!   via `autostart`; the exact Noctalia autostart command and
//!   namespace are undocumented, so Studio never guesses them
//!   — autostart carries only application names the user
//!   declared in the rice.
//!
//! This is the only target with real desktop zoom. No driftwm
//! version is claimed tested; live test belongs in a separate
//! session, never the owner's main one.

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
use scarlix_core::rice::{RiceKeybind, RiceProject};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::ProjectError;

pub const ADAPTER_ID: &str = "scarlix.driftwm";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CONFIG_PATH: &str = "driftwm/config.toml";
pub const DRIFTWM_DOCS: &str =
    "driftwm config.reference.toml + docs, main 0.24.0 (read 2026-12-28)";

fn color(rice: &RiceProject, name: &str, fallback: &str) -> String {
    rice.theme
        .tokens
        .colors
        .get(name)
        .filter(|v| v.len() == 7 && v.starts_with('#'))
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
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

/// Plain application name only — autostart entries run via
/// `sh -c` upstream, so anything with shell syntax, paths or
/// arguments is refused here, never rendered.
fn is_plain_app_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

/// Universal action -> verified driftwm action string.
fn driftwm_action(bind: &RiceKeybind) -> Option<String> {
    let action = match bind.action.as_str() {
        "close-window" => "close-window".to_string(),
        "fullscreen-window" | "toggle-windowed-fullscreen" => "toggle-fullscreen".into(),
        "maximize-column" | "maximize-window-to-edges" => "maximize-window".into(),
        "center-window" | "center-column" => "center-window".into(),
        "focus-column-left" | "focus-monitor-left" => "focus-nearest left".into(),
        "focus-column-right" | "focus-monitor-right" => "focus-nearest right".into(),
        "focus-window-up" | "focus-monitor-up" => "focus-nearest up".into(),
        "focus-window-down" | "focus-monitor-down" => "focus-nearest down".into(),
        "quit" => "quit".into(),
        "launch-app" => {
            let app = bind.app.as_deref()?;
            if !is_plain_app_name(app) {
                return None;
            }
            format!("spawn {app}")
        }
        _ => return None,
    };
    Some(action)
}

/// `Mod+Shift+Q` -> `mod+shift+q`; returns None for chords with
/// characters outside the verified modifier/key vocabulary.
fn driftwm_chord(chord: &str) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for part in chord.split('+') {
        let part = part.trim();
        if part.is_empty()
            || !part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return None;
        }
        parts.push(part.to_ascii_lowercase());
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("+"))
}

/// Render the config. Returns (toml, warnings).
pub fn render_driftwm_config(rice: &RiceProject) -> (String, Vec<String>) {
    let mut warnings = Vec::new();
    let comp = &rice.compositor;
    let mut out = String::new();
    out.push_str("# ScarLiX Studio generated driftwm config (partial).\n");
    out.push_str("# Verified keys only; validate with: driftwm --check-config\n");
    out.push_str("# A typo'd key rejects the whole file upstream.\n\n");
    // Top-level keys must precede the first section.
    out.push_str("mod_key = \"super\"\n");
    let autostart: Vec<&str> = comp
        .autostart_apps
        .iter()
        .map(|a| a.as_str())
        .filter(|a| {
            if is_plain_app_name(a) {
                true
            } else {
                warnings.push(format!(
                    "Autostart entry {a:?} is not a plain application name and was omitted (driftwm autostart runs via sh -c)."
                ));
                false
            }
        })
        .collect();
    if !autostart.is_empty() {
        let rendered: Vec<String> = autostart.iter().map(|a| toml_string(a)).collect();
        out.push_str(&format!("autostart = [{}]\n", rendered.join(", ")));
    }
    out.push('\n');

    out.push_str("[canvas]\nsize = \"infinite\"\n\n");
    out.push_str("[zoom]\nmin = \"fit\"\nmax = 2.0\nstep = 1.1\n\n");
    out.push_str("[snap]\n");
    out.push_str(&format!("gap = {:.1}\n", comp.gaps.clamp(0.0, 128.0)));
    out.push_str(&format!(
        "outer_gap = {:.1}\n\n",
        comp.gaps.clamp(0.0, 128.0)
    ));

    out.push_str("[decorations]\n");
    out.push_str(&format!(
        "bg_color = {}\n",
        toml_string(&color(rice, "surface", "#ffffff"))
    ));
    out.push_str(&format!(
        "fg_color = {}\n",
        toml_string(&color(rice, "text", "#333333"))
    ));
    out.push_str(&format!(
        "corner_radius = {:.0}\n",
        comp.corner_radius.clamp(0.0, 64.0)
    ));
    out.push_str(&format!(
        "border_width = {:.0}\n",
        comp.border_width.clamp(0.0, 32.0)
    ));
    out.push_str(&format!(
        "border_color = {}\n",
        toml_string(&color(rice, "border", "#333333"))
    ));
    out.push_str(&format!(
        "border_color_focused = {}\n",
        toml_string(&color(rice, "primary", "#333333"))
    ));
    if let Some(font) = rice
        .apps
        .font_family
        .as_deref()
        .filter(|f| !f.trim().is_empty())
    {
        out.push_str(&format!("font = {}\n", toml_string(font)));
    }
    let glass_blur = rice.material.as_ref().map(|m| m.glass.blur).unwrap_or(0.0);
    if let Some(material) = &rice.material {
        out.push_str(&format!(
            "opacity = {:.2}\n",
            material.glass.opacity.clamp(0.0, 1.0)
        ));
    }
    let blur = comp.blur && glass_blur > 0.0;
    out.push_str(&format!("blur = {blur}\n\n"));
    if blur {
        out.push_str("[effects]\n");
        out.push_str(&format!(
            "blur_radius = {:.0}\n\n",
            glass_blur.clamp(1.0, 64.0)
        ));
    }

    out.push_str("[background]\ntype = \"default\"\n\n");

    // Keybindings: only verified action mappings.
    let mut omitted_binds: Vec<String> = Vec::new();
    let mut binds = String::new();
    for bind in comp.keybinds.iter().filter(|b| b.enabled) {
        match (driftwm_chord(&bind.chord), driftwm_action(bind)) {
            (Some(chord), Some(action)) => {
                binds.push_str(&format!(
                    "{} = {}\n",
                    toml_string(&chord),
                    toml_string(&action)
                ));
            }
            _ => omitted_binds.push(format!("{} ({})", bind.chord, bind.action)),
        }
    }
    if !binds.is_empty() {
        out.push_str("[keybindings]\n");
        out.push_str(&binds);
        out.push('\n');
    }
    if !omitted_binds.is_empty() {
        warnings.push(format!(
            "Keybinds without a verified driftwm action were omitted: {}.",
            omitted_binds.join(", ")
        ));
    }

    // Window rules: exact app_id/title matchers only; wildcard
    // or regex patterns from the rice are never invented.
    let mut omitted_rules: Vec<String> = Vec::new();
    for rule in &comp.window_rules {
        let matcher = match (&rule.match_app_id, &rule.match_title) {
            (Some(app), _) if !app.contains(['*', '/', '\\']) => {
                format!("app_id = {}\n", toml_string(app))
            }
            (None, Some(title)) if !title.contains(['*', '/', '\\']) => {
                format!("title = {}\n", toml_string(title))
            }
            _ => {
                omitted_rules.push(rule.label.clone());
                continue;
            }
        };
        out.push_str("[[window_rules]]\n");
        out.push_str(&matcher);
        if let Some(fullscreen) = rule.open_fullscreen {
            out.push_str(&format!("fullscreen = {fullscreen}\n"));
        }
        if let Some(opacity) = rule.opacity {
            out.push_str(&format!("opacity = {:.2}\n", opacity.clamp(0.0, 1.0)));
        }
        if let Some(radius) = rule.corner_radius {
            out.push_str(&format!("corner_radius = {:.0}\n", radius.clamp(0.0, 64.0)));
        }
        if rule.open_floating == Some(true) || rule.open_on_workspace.is_some() {
            warnings.push(format!(
                "Window rule {:?}: floating/workspace intent has no driftwm equivalent (canvas windows float by nature, bookmarks replace workspaces) and was not rendered.",
                rule.label
            ));
        }
        out.push('\n');
    }
    if !omitted_rules.is_empty() {
        warnings.push(format!(
            "Window rules without an exact app_id/title matcher were omitted: {}.",
            omitted_rules.join(", ")
        ));
    }
    warnings.push(
        "Shell/bar/widgets are not generated here: driftwm is the compositor, a layer-shell shell (e.g. Noctalia) runs above it. Add its plain application name to autostart yourself — the exact command is undocumented upstream and Studio does not guess it."
            .into(),
    );
    (out, warnings)
}

pub fn plan_driftwm_rice_export(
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
    let (config, mut warnings) = render_driftwm_config(rice);
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &[
            (CONFIG_PATH, &content_hash(&config)),
            (scarlix_core::rice::RICE_PATH, &content_hash(&rice_content)),
        ],
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    warnings.insert(
        0,
        format!(
            "Install manually: copy {CONFIG_PATH} to ~/.config/driftwm/config.toml (back up the old one first; deleting the copy and restoring the backup rolls back), then run `driftwm --check-config` before starting a session. Test in a separate session, never your main one. Studio never writes into the live driftwm configuration. Format from {DRIFTWM_DOCS}; no version is tested."
        ),
    );
    let files = vec![
        plan_file(dest_dir, CONFIG_PATH, config, None, &mut warnings)?,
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

pub struct DriftwmAdapter;

fn binary_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

impl DesktopAdapter for DriftwmAdapter {
    fn manifest(&self) -> AdapterManifest {
        AdapterManifest {
            manifest_version: "1.0.0".into(),
            id: ADAPTER_ID.into(),
            name: "driftwm Adapter".into(),
            version: ADAPTER_VERSION.into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            description:
                "Canvas compositor config (canvas/zoom/snap/decorations/keybindings/window rules) from the verified documented format only (partial). The only target with real desktop zoom; no version tested."
                    .into(),
            license: "MIT".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "driftwm".into(),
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
                id: "driftwm".into(),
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
        let installed = binary_in_path("driftwm");
        EnvironmentInfo {
            adapter_id: ADAPTER_ID.into(),
            target_id: "driftwm".into(),
            installed: Some(installed),
            version: None,
            version_tested: false,
            support_status: if installed { "unknown" } else { "not-installed" }.into(),
            warning: Some(
                "No driftwm version is tested by Studio yet; only the documented config format is generated."
                    .into(),
            ),
            details: vec![if installed {
                "driftwm binary found in PATH (version not verified)".into()
            } else {
                "driftwm binary not found in PATH".into()
            }],
        }
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        let unknown = |id: &str, note: &str| CapabilitySupport::new(id, Unknown, Some(note));
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new("theme.colors", Partial, Some("Decoration/border colours from tokens; shell palette belongs to the shell above.")),
                CapabilitySupport::new("theme.typography", Partial, Some("Decoration font key exported; full typography unverified.")),
                CapabilitySupport::new("theme.spacing", Partial, Some("Snap gap/outer_gap exported.")),
                CapabilitySupport::new("theme.opacity", Partial, Some("Decoration opacity from glass material.")),
                CapabilitySupport::new("theme.blur", Partial, Some("Decorations blur + effects blur_radius; layer surfaces excluded upstream, live performance owner-verified.")),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens.")),
                unknown("widget.static", "Widget window rules exist upstream; Studio widget mapping unverified."),
                unknown("plugin.lifecycle", "No plugin format verified; Studio installs nothing."),
                CapabilitySupport::new("rice.bar-layout", Unsupported, Some("driftwm has no bar; a layer-shell shell runs above it.")),
                CapabilitySupport::new("rice.desktop-widgets", Unsupported, Some("Desktop widgets belong to the shell above.")),
                CapabilitySupport::new("rice.compositor-keybinds", Partial, Some("Verified action mappings only; unmapped binds omitted with a warning.")),
                CapabilitySupport::new("rice.window-rules", Partial, Some("Exact app_id/title matchers, fullscreen/opacity/radius; floating/workspace intent has no equivalent.")),
                CapabilitySupport::new("rice.compositor-layout", Partial, Some("Canvas/zoom/snap generated; tiling layout intent does not apply to a canvas.")),
                CapabilitySupport::new("preview.live", Unsupported, Some("No live preview; IPC exists upstream but Studio does not drive a live session.")),
                unknown("install.user-scope", "Install is manual copy + --check-config; Studio writes nothing live."),
            ],
        }
    }

    fn validate_project(&self, _input: &ProjectInput<'_>) -> CompatibilityReport {
        CompatibilityReport {
            adapter_id: ADAPTER_ID.into(),
            target_id: "driftwm".into(),
            target_version: None,
            findings: vec![
                CompatibilityFinding::new(
                    "driftwm.format.partial",
                    "theme",
                    CompatibilityStatus::Partial,
                    "Documented config surface (canvas/zoom/snap/decorations/keybindings/window rules) is generated with whitelisted keys only; shell/bar/widgets belong to the shell above.",
                ),
                CompatibilityFinding::new(
                    "driftwm.version.unknown",
                    "target.version",
                    CompatibilityStatus::Unknown,
                    "No driftwm version has been tested by Studio; validate with driftwm --check-config and test in a separate session.",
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
                "project has no theme tokens to export for driftwm",
            )
        })?;
        let rice = scarlix_core::rice::rice_from_template(
            "cozy-top",
            &input.manifest.project.name,
            tokens.clone(),
        )?;
        plan_driftwm_rice_export(input.manifest, &rice, dest_dir)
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
    fn config_keeps_top_level_keys_first_and_whitelisted() {
        let mut rice =
            scarlix_core::rice::rice_from_template("cozy-top", "Test", tokens()).unwrap();
        rice.compositor.autostart_apps = vec!["waybar".into(), "evil; rm -rf /".into()];
        let (toml, warnings) = render_driftwm_config(&rice);
        let mod_pos = toml.find("mod_key").unwrap();
        let section_pos = toml.find("[canvas]").unwrap();
        assert!(
            mod_pos < section_pos,
            "top-level keys must precede sections"
        );
        assert!(toml.contains("autostart = [\"waybar\"]"));
        assert!(!toml.contains("rm -rf"));
        assert!(warnings
            .iter()
            .any(|w| w.contains("plain application name")));
        assert!(toml.contains("[zoom]"));
        assert!(toml.contains("[snap]"));
        assert!(!toml.contains("[general]"));
    }

    #[test]
    fn contract_checks_pass() {
        let manifest = ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.0.0","project":{"id":"org.example.midnight-theme","name":"Midnight","version":"1.0.0","type":"theme"}}"#,
        )
        .unwrap();
        let adapter = DriftwmAdapter;
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens()),
        };
        let dest = std::env::temp_dir().join(format!("scarlix-driftwm-{}", std::process::id()));
        let failures = scarlix_adapter_sdk::contract::run_contract_checks(&adapter, &input, &dest);
        assert!(failures.is_empty(), "{failures:?}");
        let plan = adapter.plan_export(&input, &dest).unwrap();
        assert!(plan.files.iter().any(|f| f.relative_path == CONFIG_PATH));
        assert!(adapter.manifest().targets[0].version.tested.is_empty());
    }
}
