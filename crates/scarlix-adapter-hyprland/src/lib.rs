//! Hyprland compositor adapter (feature point 6, 2026-12-25).
//!
//! Renders the universal rice compositor layer (core model) into
//! one Studio-owned Lua module, `hyprland/scarlix-studio.lua`, for
//! Hyprland >= 0.57 (the `hl.*` Lua config API; the legacy
//! hyprlang `.conf` format was removed in 0.57 and is never
//! generated). The user adds a single line to their own
//! `~/.config/hypr/hyprland.lua` manually; Studio never edits it
//! (ADR-004 plan/apply, transactional apply from Milestone G).
//! niri stays the primary compositor; Hyprland is the second
//! session / gaming target.
//!
//! Format evidence: the official wiki (0.57 config options,
//! dispatchers, window/workspace rules, animations, autostart),
//! the shipped `/usr/share/hypr/hyprland.lua` example and
//! `/usr/share/hypr/stubs/hl.meta.lua` on the target machine, and
//! offline `Hyprland --verify-config` experiments against the
//! installed Hyprland 0.57.2. Evidence:
//! `docs/adapters/hyprland-verification.md`. Support is claimed
//! for Hyprland 0.57.2 only; the `hl.*` API drifts between 0.5x
//! releases, so the capability matrix pins the version.
//!
//! Safety: Lua is code. The generated module contains only
//! declarative `hl.*` calls from this adapter's allowlist, every
//! string is escaped, autostart and launch binds carry declared
//! application names only (never command lines), and nothing from
//! an imported rice/preset is ever emitted as code. Unsupported
//! universal actions are omitted with a warning, never guessed.

use std::path::Path;

use scarlix_adapter_sdk::Provenance;
use scarlix_core::rice::{normalize_chord, RiceKeybind, RiceProject};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::{ProjectError, ProjectManifest, ValidationError};

pub const ADAPTER_ID: &str = "scarlix.hyprland";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// The only Hyprland version this adapter claims support for:
/// verified offline on the target machine. Older releases have a
/// different (or no) Lua API and are refused by the matrix note,
/// never silently generated for.
pub const TESTED_HYPRLAND_VERSION: &str = "0.57.2";
pub const RICE_LUA_PATH: &str = "hyprland/scarlix-studio.lua";
/// The one line the user adds at the end of
/// `~/.config/hypr/hyprland.lua`. `pcall` keeps a missing or
/// broken module from taking the desktop down.
pub const INCLUDE_LINE: &str = "pcall(require, \"scarlix-studio\")";

/// Lua string literal with full escaping. Rice strings are already
/// bounded by core validation, but Lua is code, so escape anyway:
/// quotes, backslashes and every control character.
fn lua_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\{:03}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn lua_int(value: f64) -> String {
    format!("{}", value.round() as i64)
}

fn lua_number(value: f64) -> String {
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

/// `#RRGGBB` theme token -> Hyprland `rgba(RRGGBBEE)` gradient
/// string. Anything that is not a plain hex color falls back.
fn lua_color(value: Option<&str>, fallback: &str) -> String {
    let hex = value.unwrap_or(fallback).trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("rgba({}ee)", hex.to_ascii_lowercase())
    } else {
        format!("rgba({}ee)", fallback.trim_start_matches('#'))
    }
}

/// Universal chord -> Hyprland bind string (`SUPER + SHIFT + Q`).
/// `Mod` maps to SUPER, matching the niri convention that Mod is
/// the Super key. Key names pass through verbatim (XKB names).
fn hyprland_chord(chord: &str) -> Option<String> {
    let normalized = normalize_chord(chord)?;
    let parts: Vec<String> = normalized
        .split('+')
        .map(|part| match part {
            "Mod" | "Super" => "SUPER".to_string(),
            "Ctrl" => "CTRL".to_string(),
            "Alt" => "ALT".to_string(),
            "Shift" => "SHIFT".to_string(),
            key => key.to_string(),
        })
        .collect();
    Some(parts.join(" + "))
}

/// Universal action -> verified `hl.dsp.*` call for Hyprland
/// 0.57.2, or `None` when the action has no verified equivalent
/// (omitted with a warning, never guessed). Dispatchers come from
/// the official 0.57 dispatchers wiki and the shipped example
/// config; the generated module is checked offline with
/// `Hyprland --verify-config`.
pub fn hyprland_dispatcher(bind: &RiceKeybind) -> Option<String> {
    let workspace = |bind: &RiceKeybind| -> Option<String> {
        let arg = bind.argument.as_deref()?.trim();
        if !arg.is_empty() && arg.chars().all(|c| c.is_ascii_digit()) {
            Some(arg.to_string())
        } else if !arg.is_empty()
            && arg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            Some(lua_string(arg))
        } else {
            None
        }
    };
    Some(match bind.action.as_str() {
        "close-window" => "hl.dsp.window.close()".into(),
        "fullscreen-window" => "hl.dsp.window.fullscreen()".into(),
        "toggle-windowed-fullscreen" => "hl.dsp.window.fullscreen({ mode = \"maximized\" })".into(),
        "focus-column-left" => "hl.dsp.focus({ direction = \"left\" })".into(),
        "focus-column-right" => "hl.dsp.focus({ direction = \"right\" })".into(),
        "focus-window-down" => "hl.dsp.focus({ direction = \"down\" })".into(),
        "focus-window-up" => "hl.dsp.focus({ direction = \"up\" })".into(),
        "focus-workspace-down" => "hl.dsp.focus({ workspace = \"e+1\" })".into(),
        "focus-workspace-up" => "hl.dsp.focus({ workspace = \"e-1\" })".into(),
        "move-column-left" => "hl.dsp.window.move({ direction = \"left\" })".into(),
        "move-column-right" => "hl.dsp.window.move({ direction = \"right\" })".into(),
        "move-window-down" => "hl.dsp.window.move({ direction = \"down\" })".into(),
        "move-window-up" => "hl.dsp.window.move({ direction = \"up\" })".into(),
        "move-column-to-workspace-down" | "move-window-to-workspace-down" => {
            "hl.dsp.window.move({ workspace = \"e+1\" })".into()
        }
        "move-column-to-workspace-up" | "move-window-to-workspace-up" => {
            "hl.dsp.window.move({ workspace = \"e-1\" })".into()
        }
        "toggle-window-floating" => "hl.dsp.window.float({ action = \"toggle\" })".into(),
        "center-window" => "hl.dsp.window.center()".into(),
        "quit" => "hl.dsp.exit()".into(),
        "focus-workspace" => format!("hl.dsp.focus({{ workspace = {} }})", workspace(bind)?),
        "move-column-to-workspace" | "move-window-to-workspace" => {
            format!("hl.dsp.window.move({{ workspace = {} }})", workspace(bind)?)
        }
        // Declared application name only; core validation already
        // refuses command lines, arguments and paths.
        "launch-app" => format!("hl.dsp.exec_cmd({})", lua_string(bind.app.as_deref()?)),
        _ => return None,
    })
}

/// Enabled keybinds whose action has no verified Hyprland
/// equivalent. They are omitted from the module and reported.
pub fn unsupported_binds(rice: &RiceProject) -> Vec<String> {
    rice.compositor
        .keybinds
        .iter()
        .filter(|b| b.enabled && hyprland_dispatcher(b).is_none())
        .map(|b| format!("{} ({})", b.chord, b.action))
        .collect()
}

/// Validate a rice against the verified Hyprland vocabulary.
pub fn validate_rice_for_hyprland(rice: &RiceProject) -> Result<(), ProjectError> {
    let mut issues = rice.validate();
    if rice.compositor.target != "hyprland" {
        issues.push(ValidationError::new(
            "compositor.target",
            format!(
                "this adapter renders Hyprland only, got {:?} (unknown target)",
                rice.compositor.target
            ),
        ));
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(ProjectError::invalid(issues))
    }
}

/// Render the Studio-owned Hyprland Lua module for a rice.
/// Deterministic: same rice in, same bytes out. Declarative
/// `hl.*` calls only; the single function is the fixed autostart
/// handler shape from the official docs.
pub fn render_hyprland_rice_lua(rice: &RiceProject) -> Result<String, ProjectError> {
    validate_rice_for_hyprland(rice)?;
    let comp = &rice.compositor;
    let colors = &rice.theme.tokens.colors;
    let active = lua_color(colors.get("primary").map(String::as_str), "#9b87ff");
    let inactive = lua_color(colors.get("border").map(String::as_str), "#343c50");
    let mut out = String::new();
    out.push_str("-- Generated by ScarLiX Studio from a rice project. Settings only.\n");
    out.push_str("-- Install: copy this file to ~/.config/hypr/scarlix-studio.lua and add\n");
    out.push_str("-- ONE line at the END of ~/.config/hypr/hyprland.lua:\n");
    out.push_str(&format!("--     {INCLUDE_LINE}\n"));
    out.push_str("-- Studio never edits your own config. Removing the line returns\n");
    out.push_str("-- to your previous setup; Hyprland reloads on save.\n");
    out.push_str(&format!(
        "-- Verified against Hyprland {TESTED_HYPRLAND_VERSION} (offline --verify-config).\n\n"
    ));

    // General + decoration + blur + animations switch.
    out.push_str("hl.config({\n");
    out.push_str("    general = {\n");
    out.push_str(&format!(
        "        gaps_in = {},\n",
        lua_int((comp.gaps / 2.0).round())
    ));
    out.push_str(&format!("        gaps_out = {},\n", lua_int(comp.gaps)));
    out.push_str(&format!(
        "        border_size = {},\n",
        lua_int(comp.border_width)
    ));
    out.push_str("        col = {\n");
    out.push_str(&format!(
        "            active_border = {},\n",
        lua_string(&active)
    ));
    out.push_str(&format!(
        "            inactive_border = {},\n",
        lua_string(&inactive)
    ));
    out.push_str("        },\n");
    out.push_str(&format!("        allow_tearing = {},\n", comp.gaming));
    out.push_str(&format!("        layout = {},\n", lua_string(&comp.layout)));
    out.push_str("    },\n");
    out.push_str("    decoration = {\n");
    out.push_str(&format!(
        "        rounding = {},\n",
        lua_int(comp.corner_radius)
    ));
    out.push_str("        active_opacity = 1.0,\n");
    out.push_str("        inactive_opacity = 1.0,\n");
    out.push_str("        shadow = {\n");
    out.push_str("            enabled = true,\n");
    out.push_str("            range = 4,\n");
    out.push_str("            render_power = 3,\n");
    out.push_str("        },\n");
    out.push_str("        blur = {\n");
    out.push_str(&format!("            enabled = {},\n", comp.blur));
    out.push_str("            size = 8,\n");
    out.push_str("            passes = 2,\n");
    out.push_str("            vibrancy = 0.1696,\n");
    out.push_str("        },\n");
    out.push_str("    },\n");
    out.push_str("    animations = {\n");
    out.push_str(&format!("        enabled = {},\n", comp.animations));
    out.push_str("    },\n");
    out.push_str("})\n");

    // Animation curves + leaves (shipped example values).
    if comp.animations {
        out.push_str(
            "\nhl.curve(\"scarlixEase\", { type = \"bezier\", points = { {0.23, 1}, {0.32, 1} } })\n",
        );
        out.push_str(
            "hl.curve(\"scarlixQuick\", { type = \"bezier\", points = { {0.15, 0}, {0.1, 1} } })\n",
        );
        for (leaf, speed, curve, style) in [
            ("global", "10", "scarlixEase", None),
            ("border", "5.39", "scarlixEase", None),
            ("windows", "4.79", "scarlixEase", None),
            ("windowsIn", "4.1", "scarlixEase", Some("popin 87%")),
            ("windowsOut", "1.49", "scarlixQuick", Some("popin 87%")),
            ("fade", "3.03", "scarlixQuick", None),
            ("layers", "3.81", "scarlixEase", None),
            ("workspaces", "1.94", "scarlixEase", Some("fade")),
        ] {
            let style = style
                .map(|s| format!(", style = {}", lua_string(s)))
                .unwrap_or_default();
            out.push_str(&format!(
                "hl.animation({{ leaf = {}, enabled = true, speed = {speed}, bezier = {}{style} }})\n",
                lua_string(leaf),
                lua_string(curve)
            ));
        }
    }

    // Layout parameters (shipped example values per layout).
    out.push_str("\nhl.config({\n");
    match comp.layout.as_str() {
        "master" => out.push_str("    master = { new_status = \"master\" },\n"),
        "scrolling" => out.push_str("    scrolling = { fullscreen_on_one_column = true },\n"),
        _ => out.push_str("    dwindle = { preserve_split = true },\n"),
    }
    out.push_str("})\n");

    // Workspace rules: every workspace a window rule opens on gets
    // the rice layout, so the composition is consistent.
    let mut workspaces: Vec<&str> = Vec::new();
    for rule in comp.window_rules.iter().filter(|r| r.enabled) {
        if let Some(ws) = rule.open_on_workspace.as_deref() {
            if !workspaces.contains(&ws) {
                workspaces.push(ws);
            }
        }
    }
    for ws in workspaces {
        out.push_str(&format!(
            "\nhl.workspace_rule({{ workspace = {}, layout = {} }})\n",
            lua_string(ws),
            lua_string(&comp.layout)
        ));
    }

    // Window rules.
    for rule in comp.window_rules.iter().filter(|r| r.enabled) {
        out.push_str(&format!("\n-- {}\n", rule.label.replace(['\n', '\r'], " ")));
        out.push_str("hl.window_rule({\n");
        out.push_str(&format!("    name = {},\n", lua_string(&rule.id)));
        let mut matchers = Vec::new();
        if let Some(app_id) = &rule.match_app_id {
            matchers.push(format!("class = {}", lua_string(app_id)));
        }
        if let Some(title) = &rule.match_title {
            matchers.push(format!("title = {}", lua_string(title)));
        }
        if !matchers.is_empty() {
            out.push_str(&format!("    match = {{ {} }},\n", matchers.join(", ")));
        }
        if let Some(value) = rule.open_floating {
            out.push_str(&format!("    float = {value},\n"));
        }
        if let Some(ws) = &rule.open_on_workspace {
            out.push_str(&format!("    workspace = {},\n", lua_string(ws)));
        }
        if let Some(value) = rule.open_maximized {
            out.push_str(&format!("    maximize = {value},\n"));
        }
        if let Some(value) = rule.open_fullscreen {
            out.push_str(&format!("    fullscreen = {value},\n"));
        }
        if let Some(opacity) = rule.opacity {
            out.push_str(&format!(
                "    opacity = {},\n",
                lua_string(&format!("{} override", lua_number(opacity)))
            ));
        }
        if let Some(radius) = rule.corner_radius {
            out.push_str(&format!("    rounding = {},\n", lua_int(radius)));
        }
        out.push_str("})\n");
    }

    // Gaming preset: tearing is experimental upstream, so it is
    // opt-in via the rice gaming flag and scoped to game content.
    if comp.gaming {
        out.push_str("\n-- Gaming preset (tearing is experimental upstream).\n");
        out.push_str("hl.window_rule({\n");
        out.push_str("    name = \"scarlix-gaming\",\n");
        out.push_str("    match = { content = \"game\" },\n");
        out.push_str("    immediate = true,\n");
        out.push_str("    no_blur = true,\n");
        out.push_str("    no_anim = true,\n");
        out.push_str("})\n");
    }

    // Keybinds (allowlisted dispatchers only).
    let binds: Vec<&RiceKeybind> = comp
        .keybinds
        .iter()
        .filter(|b| b.enabled && hyprland_dispatcher(b).is_some())
        .collect();
    if !binds.is_empty() {
        out.push('\n');
        for bind in binds {
            let chord = hyprland_chord(&bind.chord).unwrap_or_else(|| bind.chord.clone());
            let dispatcher = hyprland_dispatcher(bind).unwrap_or_default();
            out.push_str(&format!("hl.bind({}, {dispatcher})\n", lua_string(&chord)));
        }
    }

    // Autostart: fixed handler shape, declared names only.
    if !comp.autostart_apps.is_empty() {
        out.push_str("\nhl.on(\"hyprland.start\", function()\n");
        for app in &comp.autostart_apps {
            out.push_str(&format!("    hl.exec_cmd({})\n", lua_string(app)));
        }
        out.push_str("end)\n");
    }
    Ok(out)
}

/// Plan a Hyprland rice export: the generated Lua module, the
/// universal rice model and the export manifest. Planning never
/// writes; apply is transactional (Milestone G) into a
/// user-chosen directory — never the live config directory.
pub fn plan_hyprland_rice_export(
    manifest: &ProjectManifest,
    rice: &RiceProject,
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let mut issues = manifest.validate();
    if let Err(e) = validate_rice_for_hyprland(rice) {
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
    let lua_content = render_hyprland_rice_lua(rice)?;
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &[
            (RICE_LUA_PATH, &content_hash(&lua_content)),
            (scarlix_core::rice::RICE_PATH, &content_hash(&rice_content)),
        ],
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    let mut warnings = vec![
        format!(
            "Install manually: copy {RICE_LUA_PATH} to ~/.config/hypr/scarlix-studio.lua and add one line at the END of ~/.config/hypr/hyprland.lua: {INCLUDE_LINE} — Studio never edits your own config. The last hl.config() wins, so the require line goes last; removing it returns to your previous setup. Support is claimed for Hyprland {TESTED_HYPRLAND_VERSION} only (offline --verify-config); live behavior in a running session is owner-verified only."
        ),
        "Keybinds in the module are added after your own binds; if a chord duplicates one of yours, check the result in your session — Studio reports conflicts inside the rice, not against your existing config, which it never reads.".into(),
    ];
    let unsupported = unsupported_binds(rice);
    if !unsupported.is_empty() {
        warnings.push(format!(
            "These keybinds have no verified Hyprland equivalent and were omitted, never guessed: {}",
            unsupported.join(", ")
        ));
    }
    if rice.compositor.gaming {
        warnings.push(
            "Gaming preset enables allow_tearing (experimental upstream) scoped to game content windows.".into(),
        );
    }
    let files = vec![
        plan_file(dest_dir, RICE_LUA_PATH, lua_content, None, &mut warnings)?,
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
        let mut rice = rice_from_template("cozy-top", "Midnight Cozy", tokens).unwrap();
        rice.compositor.target = "hyprland".into();
        rice
    }

    #[test]
    fn golden_lua_for_minimal_rice() {
        let mut r = rice();
        r.compositor.keybinds.retain(|b| {
            ["close-window", "launch-terminal", "workspace-1"].contains(&b.id.as_str())
        });
        r.compositor.autostart_apps = vec!["noctalia".into()];
        let lua = render_hyprland_rice_lua(&r).unwrap();
        let expected = r##"-- Generated by ScarLiX Studio from a rice project. Settings only.
-- Install: copy this file to ~/.config/hypr/scarlix-studio.lua and add
-- ONE line at the END of ~/.config/hypr/hyprland.lua:
--     pcall(require, "scarlix-studio")
-- Studio never edits your own config. Removing the line returns
-- to your previous setup; Hyprland reloads on save.
-- Verified against Hyprland 0.57.2 (offline --verify-config).

hl.config({
    general = {
        gaps_in = 6,
        gaps_out = 12,
        border_size = 2,
        col = {
            active_border = "rgba(9b87ffee)",
            inactive_border = "rgba(343c50ee)",
        },
        allow_tearing = false,
        layout = "dwindle",
    },
    decoration = {
        rounding = 14,
        active_opacity = 1.0,
        inactive_opacity = 1.0,
        shadow = {
            enabled = true,
            range = 4,
            render_power = 3,
        },
        blur = {
            enabled = true,
            size = 8,
            passes = 2,
            vibrancy = 0.1696,
        },
    },
    animations = {
        enabled = true,
    },
})

hl.curve("scarlixEase", { type = "bezier", points = { {0.23, 1}, {0.32, 1} } })
hl.curve("scarlixQuick", { type = "bezier", points = { {0.15, 0}, {0.1, 1} } })
hl.animation({ leaf = "global", enabled = true, speed = 10, bezier = "scarlixEase" })
hl.animation({ leaf = "border", enabled = true, speed = 5.39, bezier = "scarlixEase" })
hl.animation({ leaf = "windows", enabled = true, speed = 4.79, bezier = "scarlixEase" })
hl.animation({ leaf = "windowsIn", enabled = true, speed = 4.1, bezier = "scarlixEase", style = "popin 87%" })
hl.animation({ leaf = "windowsOut", enabled = true, speed = 1.49, bezier = "scarlixQuick", style = "popin 87%" })
hl.animation({ leaf = "fade", enabled = true, speed = 3.03, bezier = "scarlixQuick" })
hl.animation({ leaf = "layers", enabled = true, speed = 3.81, bezier = "scarlixEase" })
hl.animation({ leaf = "workspaces", enabled = true, speed = 1.94, bezier = "scarlixEase", style = "fade" })

hl.config({
    dwindle = { preserve_split = true },
})

-- Picture-in-Picture floats
hl.window_rule({
    name = "picture-in-picture",
    match = { class = "firefox$", title = "^Picture-in-Picture$" },
    float = true,
})

hl.bind("SUPER + Q", hl.dsp.window.close())
hl.bind("SUPER + T", hl.dsp.exec_cmd("alacritty"))
hl.bind("SUPER + 1", hl.dsp.focus({ workspace = 1 }))

hl.on("hyprland.start", function()
    hl.exec_cmd("noctalia")
end)
"##;
        assert_eq!(lua, expected);
        assert_eq!(lua, render_hyprland_rice_lua(&r).unwrap());
    }

    #[test]
    fn unsupported_binds_omitted_and_reported() {
        let r = rice();
        let lua = render_hyprland_rice_lua(&r).unwrap();
        assert!(!lua.contains("screenshot"));
        assert!(!lua.contains("show-hotkey-overlay"));
        let unsupported = unsupported_binds(&r);
        assert!(unsupported.iter().any(|u| u.contains("screenshot")));
        assert!(lua.contains("hl.dsp.focus({ workspace = 5 })"));
    }

    #[test]
    fn dangerous_inputs_refused_or_escaped() {
        // Command-line autostart is refused by core validation.
        let mut r = rice();
        r.compositor.autostart_apps = vec!["rm -rf /".into()];
        assert!(render_hyprland_rice_lua(&r).is_err());
        // A quote in a window-rule pattern is escaped, never code.
        let mut r = rice();
        r.compositor.window_rules[0].match_title = Some("a\\b".into());
        let lua = render_hyprland_rice_lua(&r).unwrap();
        assert!(lua.contains("a\\\\b"));
        // Unknown target refused.
        let mut r = rice();
        r.compositor.target = "niri".into();
        assert!(render_hyprland_rice_lua(&r).is_err());
    }

    #[test]
    fn gaming_and_layouts_render() {
        let mut r = rice();
        r.compositor.gaming = true;
        r.compositor.layout = "scrolling".into();
        r.compositor.window_rules[0].open_on_workspace = Some("chat".into());
        let lua = render_hyprland_rice_lua(&r).unwrap();
        assert!(lua.contains("allow_tearing = true"));
        assert!(lua.contains("immediate = true"));
        assert!(lua.contains("scrolling = { fullscreen_on_one_column = true }"));
        assert!(lua.contains("hl.workspace_rule({ workspace = \"chat\", layout = \"scrolling\" })"));
        assert!(lua.contains("workspace = \"chat\""));
    }

    #[test]
    fn plan_export_files_and_warnings() {
        let manifest = ProjectManifest::from_json(include_str!(
            "../../../examples/rices/midnight-cozy/project.sudp.json"
        ))
        .unwrap();
        let dir = std::env::temp_dir().join("scarlix-hyprland-rice-plan-test");
        let plan = plan_hyprland_rice_export(&manifest, &rice(), &dir).unwrap();
        let paths: Vec<&str> = plan
            .files
            .iter()
            .map(|f| f.relative_path.as_str())
            .collect();
        assert!(paths.contains(&RICE_LUA_PATH));
        assert!(paths.contains(&"rice/rice.json"));
        assert!(plan.warnings.iter().any(|w| w.contains(INCLUDE_LINE)));
        assert!(plan
            .warnings
            .iter()
            .any(|w| w.contains("omitted, never guessed")));
    }
}
