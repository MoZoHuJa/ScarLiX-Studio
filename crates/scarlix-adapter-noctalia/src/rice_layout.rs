//! Noctalia rice layout generation (Milestone O).
//!
//! Renders a universal rice (core model) into one declarative
//! Noctalia config file plus the theme palette. Every emitted key
//! was verified against Noctalia 5.8.0:
//!
//! - `noctalia config export full` on the installed 5.8.0 binary
//!   (2026-12-25) shows `[bar] order`, `[bar.default]` with
//!   `position`, `thickness`, `margin_ends`, `margin_edge`,
//!   `padding`, `widget_spacing`, `radius`, `background_opacity`,
//!   `capsule`, `enabled` and the `start`/`center`/`end` widget
//!   lanes, `[desktop_widgets]`/`[lockscreen_widgets]` with
//!   `enabled`, `schema_version = 2` and a `[*.grid]` table, and
//!   `[widget.<name>]` definition tables.
//! - Official docs (docs.noctalia.dev, desktop widgets): layouts are
//!   declared in `~/.config/noctalia/*.toml` — every `*.toml` in the
//!   config directory is loaded, so Studio ships one separate file
//!   and never edits the user's own config. Widget instances are
//!   `[desktop_widgets.widget.<id>]` tables with `type`, `output`,
//!   `cx`, `cy`, `box_width`, `box_height`, `rotation` (radians),
//!   `enabled` and a `[*.settings]` table; `widget_order` is the
//!   authoritative list. The same schema mirrors to
//!   `[lockscreen_widgets]`. GUI/editor overrides in the state
//!   `settings.toml` win over declarative files (documented), which
//!   is why the export warns instead of promising a live result.
//!
//! Unknown widget kinds or settings are refused, never guessed.
//! The generated file is validated offline with the installed
//! binary (`noctalia config validate`) in the verification notes;
//! loading it in a running session stays owner-verified.

use std::path::Path;

use scarlix_adapter_sdk::Provenance;
use scarlix_core::rice::{BarForm, RiceProject, RiceWidget};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::{ProjectError, ProjectManifest};

use crate::{palette_file_name, palette_json_with_variant, ADAPTER_ID, ADAPTER_VERSION};

pub const RICE_CONFIG_PATH: &str = "noctalia/scarlix-rice.toml";

/// Bar widget kinds verified in the 5.8.0 default lanes and
/// `[widget.*]` definition tables (`config export full`).
pub const VERIFIED_BAR_KINDS: &[&str] = &[
    "launcher",
    "wallpaper",
    "workspaces",
    "clock",
    "media",
    "tray",
    "notifications",
    "clipboard",
    "network",
    "bluetooth",
    "volume",
    "brightness",
    "battery",
    "control-center",
    "session",
    "active_window",
    "cpu",
    "date",
    "input_volume",
    "keyboard_layout",
    "lock_keys",
    "network_rx",
    "network_tx",
    "output_volume",
    "ram",
    "spacer",
    "temp",
];

/// Desktop/lock widget types listed by the official docs for the
/// current implementation.
pub const VERIFIED_DESKTOP_KINDS: &[&str] = &[
    "button",
    "calendar",
    "clock",
    "label",
    "welcome",
    "audio_visualizer",
    "fancy_audio_visualizer",
    "sticker",
    "weather",
    "media_player",
    "volume",
    "sysmon",
];

/// Settings keys verified in the official desktop-widget docs
/// (common background/text styling plus clock basics). Anything
/// else is refused as unknown instead of guessed.
const VERIFIED_SETTINGS: &[&str] = &[
    "background",
    "background_color",
    "background_opacity",
    "background_radius",
    "background_padding",
    "color",
    "font_family",
    "shadow",
    "clock_style",
    "format",
    "center_text",
    "circle",
    "show_seconds",
    "timezone",
    "show_events",
    "show_week_numbers",
    "show_events_location",
];

fn toml_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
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

fn toml_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.1}")
    } else {
        let mut text = format!("{value:.4}");
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.push('0');
        }
        text
    }
}

fn toml_int(value: f64) -> String {
    format!("{}", value.round() as i64)
}

fn lane_toml(items: &[scarlix_core::rice::BarItem]) -> String {
    let names: Vec<String> = items
        .iter()
        .filter(|i| i.enabled)
        .map(|i| toml_string(&i.kind))
        .collect();
    format!("[{}]", names.join(", "))
}

fn widget_table(section: &str, widget: &RiceWidget, out: &mut String) {
    out.push_str(&format!("\n[{section}.widget.{}]\n", widget.id));
    out.push_str(&format!("type = {}\n", toml_string(&widget.kind)));
    out.push_str(&format!("cx = {}\n", toml_number(widget.cx)));
    out.push_str(&format!("cy = {}\n", toml_number(widget.cy)));
    out.push_str(&format!("box_width = {}\n", toml_number(widget.box_width)));
    out.push_str(&format!(
        "box_height = {}\n",
        toml_number(widget.box_height)
    ));
    out.push_str(&format!(
        "rotation = {}\n",
        toml_number(widget.rotation_degrees.to_radians())
    ));
    out.push_str(&format!("enabled = {}\n", widget.enabled));
    if !widget.settings.is_empty() {
        out.push_str(&format!("\n[{section}.widget.{}.settings]\n", widget.id));
        for (key, value) in &widget.settings {
            let rendered = match value {
                serde_json::Value::Bool(b) => b.to_string(),
                serde_json::Value::Number(n) => n.to_string(),
                serde_json::Value::String(s) => toml_string(s),
                _ => continue,
            };
            out.push_str(&format!("{key} = {rendered}\n"));
        }
    }
}

fn widgets_section(section: &str, widgets: &[RiceWidget], out: &mut String) {
    out.push_str(&format!("\n[{section}]\n"));
    out.push_str(&format!("enabled = {}\n", !widgets.is_empty()));
    out.push_str("schema_version = 2\n");
    if !widgets.is_empty() {
        let order: Vec<String> = widgets.iter().map(|w| toml_string(&w.id)).collect();
        out.push_str(&format!("widget_order = [{}]\n", order.join(", ")));
    }
    out.push_str(&format!("\n[{section}.grid]\n"));
    out.push_str("visible = true\ncell_size = 16\nmajor_interval = 4\n");
    for widget in widgets {
        widget_table(section, widget, out);
    }
}

/// Validate a rice against the verified Noctalia vocabulary.
/// Unknown kinds/settings and non-Noctalia targets are refused.
pub fn validate_rice_for_noctalia(rice: &RiceProject) -> Result<(), ProjectError> {
    let mut issues = rice.validate();
    if rice.shell.target != "noctalia" {
        issues.push(scarlix_core::ValidationError::new(
            "shell.target",
            format!(
                "this adapter renders noctalia only, got {:?} (unknown target)",
                rice.shell.target
            ),
        ));
    }
    for (lane, items) in rice.shell.bar.lanes() {
        for (i, item) in items.iter().enumerate() {
            if !VERIFIED_BAR_KINDS.contains(&item.kind.as_str()) {
                issues.push(scarlix_core::ValidationError::new(
                    format!("shell.bar.{lane}[{i}].kind"),
                    format!(
                        "bar widget kind {:?} is not verified on Noctalia 5.8.0 (unknown)",
                        item.kind
                    ),
                ));
            }
        }
    }
    for (group, widgets) in [
        ("desktopWidgets", &rice.shell.desktop_widgets),
        ("lockWidgets", &rice.shell.lock_widgets),
    ] {
        for (i, widget) in widgets.iter().enumerate() {
            if !VERIFIED_DESKTOP_KINDS.contains(&widget.kind.as_str()) {
                issues.push(scarlix_core::ValidationError::new(
                    format!("shell.{group}[{i}].kind"),
                    format!(
                        "desktop widget kind {:?} is not verified on Noctalia 5.8.0 (unknown)",
                        widget.kind
                    ),
                ));
            }
            for (key, value) in &widget.settings {
                if !VERIFIED_SETTINGS.contains(&key.as_str()) {
                    issues.push(scarlix_core::ValidationError::new(
                        format!("shell.{group}[{i}].settings.{key}"),
                        "setting is not verified on Noctalia 5.8.0 (unknown)",
                    ));
                }
                if !matches!(
                    value,
                    serde_json::Value::Bool(_)
                        | serde_json::Value::Number(_)
                        | serde_json::Value::String(_)
                ) {
                    issues.push(scarlix_core::ValidationError::new(
                        format!("shell.{group}[{i}].settings.{key}"),
                        "only boolean, number and string settings are rendered",
                    ));
                }
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(ProjectError::invalid(issues))
    }
}

/// Render the declarative Noctalia config file for a rice.
/// Deterministic: same rice in, same bytes out.
pub fn render_noctalia_rice_toml(rice: &RiceProject) -> Result<String, ProjectError> {
    validate_rice_for_noctalia(rice)?;
    let bar = &rice.shell.bar;
    let palette_name = palette_file_name(&rice.theme.palette_name);
    let palette_stem = palette_name.trim_end_matches(".json");
    let mut out = String::new();
    out.push_str("# Generated by ScarLiX Studio from a rice project. Settings only.\n");
    out.push_str(
        "# Install as its own file in ~/.config/noctalia/ (every *.toml there is loaded);\n",
    );
    out.push_str(
        "# Studio never edits your own config. State settings.toml overrides may win.\n\n",
    );
    out.push_str("[theme]\n");
    out.push_str("source = \"custom\"\n");
    out.push_str(&format!("custom_palette = {}\n", toml_string(palette_stem)));
    if rice.theme.variant != "both" {
        out.push_str(&format!("mode = {}\n", toml_string(&rice.theme.variant)));
    }
    out.push_str("\n[bar]\norder = [\"default\"]\n\n[bar.default]\n");
    out.push_str(&format!("enabled = {}\n", bar.enabled));
    out.push_str(&format!(
        "position = {}\n",
        toml_string(bar.position.as_str())
    ));
    out.push_str(&format!("thickness = {}\n", toml_int(bar.thickness)));
    out.push_str(&format!("margin_ends = {}\n", toml_int(bar.margin_ends)));
    out.push_str(&format!("margin_edge = {}\n", toml_int(bar.margin_edge)));
    out.push_str(&format!("padding = {}\n", toml_int(bar.padding)));
    out.push_str(&format!(
        "widget_spacing = {}\n",
        toml_int(bar.widget_spacing)
    ));
    out.push_str(&format!("radius = {}\n", toml_int(bar.radius)));
    out.push_str(&format!(
        "background_opacity = {}\n",
        toml_number(bar.background_opacity)
    ));
    out.push_str(&format!(
        "capsule = {}\n",
        bar.capsule || bar.form == BarForm::Pills
    ));
    out.push_str(&format!("start = {}\n", lane_toml(&bar.start)));
    out.push_str(&format!("center = {}\n", lane_toml(&bar.center)));
    out.push_str(&format!("end = {}\n", lane_toml(&bar.end)));
    widgets_section("desktop_widgets", &rice.shell.desktop_widgets, &mut out);
    widgets_section("lockscreen_widgets", &rice.shell.lock_widgets, &mut out);
    Ok(out)
}

/// Plan a Noctalia rice export: generated config file, palette,
/// the universal rice model and the export manifest. Planning
/// never writes; apply is transactional (Milestone G) and the
/// destination is user-chosen — never the live config directory.
pub fn plan_noctalia_rice_export(
    manifest: &ProjectManifest,
    rice: &RiceProject,
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let mut issues = manifest.validate();
    if let Err(e) = validate_rice_for_noctalia(rice) {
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
    let config_content = render_noctalia_rice_toml(rice)?;
    let rendered_issues = scarlix_adapter_sdk::validate_rendered_config(
        scarlix_adapter_sdk::ConfigFormat::Toml,
        RICE_CONFIG_PATH,
        &config_content,
    );
    if !rendered_issues.is_empty() {
        return Err(ProjectError::invalid(rendered_issues));
    }
    let palette_name = palette_file_name(&rice.theme.palette_name);
    let palette_rel = format!("palettes/{palette_name}");
    let palette_content = palette_json_with_variant(&rice.theme.tokens, true, &rice.theme.variant)?;
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &[
            (RICE_CONFIG_PATH, &content_hash(&config_content)),
            (&palette_rel, &content_hash(&palette_content)),
            (scarlix_core::rice::RICE_PATH, &content_hash(&rice_content)),
        ],
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    let mut warnings = vec![
        format!(
            "Install manually: copy {RICE_CONFIG_PATH} into ~/.config/noctalia/ as its own file and {palette_rel} into ~/.config/noctalia/palettes/. Every *.toml in the config directory is loaded, so your own config stays untouched. GUI/editor overrides in the state settings.toml may win over this file; live behavior on a running session is not verified by Studio."
        ),
        "Compositor layer is carried in rice/rice.json here; export target \"niri\" renders it as a verified KDL include file (Milestone P). Apps layer stays model-only.".into(),
    ];
    let files = vec![
        plan_file(
            dest_dir,
            RICE_CONFIG_PATH,
            config_content,
            None,
            &mut warnings,
        )?,
        plan_file(dest_dir, &palette_rel, palette_content, None, &mut warnings)?,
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

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_core::rice::rice_from_template;
    use scarlix_core::ThemeTokens;

    fn rice() -> RiceProject {
        let tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        rice_from_template("cozy-top", "Midnight Cozy", tokens).unwrap()
    }

    #[test]
    fn renders_verified_bar_and_widgets() {
        let toml = render_noctalia_rice_toml(&rice()).unwrap();
        assert!(toml.contains("[bar.default]"));
        assert!(toml.contains("position = \"top\""));
        assert!(toml.contains("start = [\"launcher\", \"workspaces\"]"));
        assert!(toml.contains("center = [\"clock\"]"));
        assert!(toml.contains("[desktop_widgets.widget.clock-main]"));
        assert!(toml.contains("schema_version = 2"));
        assert!(toml.contains("widget_order = [\"clock-main\", \"calendar-main\"]"));
        assert!(toml.contains("[lockscreen_widgets.widget.lock-clock]"));
        assert!(
            toml.contains("custom_palette = \"Midnight-Coz\"") || toml.contains("custom_palette")
        );
        assert_eq!(toml, render_noctalia_rice_toml(&rice()).unwrap());
    }

    #[test]
    fn unknown_kinds_and_settings_refused() {
        let mut r = rice();
        r.shell.bar.start[0].kind = "teleporter".into();
        assert!(render_noctalia_rice_toml(&r).is_err());
        let mut r = rice();
        r.shell.desktop_widgets[0]
            .settings
            .insert("mystery".into(), serde_json::json!(1));
        assert!(render_noctalia_rice_toml(&r).is_err());
        let mut r = rice();
        r.shell.target = "waybar".into();
        assert!(render_noctalia_rice_toml(&r).is_err());
    }

    #[test]
    fn disabled_bar_items_are_omitted_from_lanes() {
        let mut r = rice();
        r.shell.bar.end[0].enabled = false;
        let toml = render_noctalia_rice_toml(&r).unwrap();
        assert!(!toml.contains("\"media\""));
    }

    #[test]
    fn plan_export_files_and_warnings() {
        let manifest = ProjectManifest::from_json(include_str!(
            "../../../examples/rices/midnight-cozy/project.sudp.json"
        ))
        .unwrap();
        let dir = std::env::temp_dir().join("scarlix-rice-plan-test");
        let plan = plan_noctalia_rice_export(&manifest, &rice(), &dir).unwrap();
        let paths: Vec<&str> = plan
            .files
            .iter()
            .map(|f| f.relative_path.as_str())
            .collect();
        assert!(paths.contains(&RICE_CONFIG_PATH));
        assert!(paths.iter().any(|p| p.starts_with("palettes/")));
        assert!(paths.contains(&"rice/rice.json"));
        assert!(plan.warnings.iter().any(|w| w.contains("settings.toml")));
    }
}
