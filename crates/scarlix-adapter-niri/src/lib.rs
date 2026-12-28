//! Niri compositor adapter (Milestone P).
//!
//! Renders the universal rice compositor layer (core model) into one
//! Studio-owned KDL include file, `niri/scarlix-rice.kdl`. The user
//! adds a single include line to their own config manually; Studio
//! never edits it (ADR-004 plan/apply, transactional apply from
//! Milestone G).
//!
//! Every emitted construct was verified against the installed
//! niri 26.04 on the target machine — the shipped
//! `/usr/share/doc/niri/default-config.kdl`, `niri msg action
//! --help`, the official wiki, and offline `niri validate -c`
//! experiments with a probe config that includes the generated
//! file. Evidence: `docs/adapters/niri-verification.md`. Support is
//! claimed for niri 26.04 only.
//!
//! Safety decision: a rice can bind `launch-app` with a declared
//! application name only, rendered as `spawn "<name>";` with a
//! single argument. `spawn-sh`, shell commands, arguments and
//! autostart are not representable in the rice model at all.

use std::path::Path;

use scarlix_adapter_sdk::Provenance;
use scarlix_core::rice::{normalize_chord, universal_action, ActionArgument, RiceProject};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::{ProjectError, ProjectManifest, ValidationError};
use serde::Serialize;

pub const ADAPTER_ID: &str = "scarlix.niri";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const TESTED_NIRI_VERSION: &str = "26.04";
pub const RICE_KDL_PATH: &str = "niri/scarlix-rice.kdl";
/// The one line the user adds at the end of `~/.config/niri/config.kdl`.
pub const INCLUDE_LINE: &str = "include optional=true \"scarlix-rice.kdl\"";

/// Universal action id -> verified niri action name. Identity for
/// every action except `launch-app`, which renders as `spawn` with
/// one declared application name. The niri names come from
/// `niri msg action --help` on the installed 26.04 binary; anything
/// not in this table is refused, never guessed.
pub fn niri_action_name(universal_id: &str) -> Option<&'static str> {
    let action = universal_action(universal_id)?;
    Some(match action.id {
        "launch-app" => "spawn",
        other => other,
    })
}

/// Honest per-feature support for compositor targets. Statuses are
/// `supported` / `partial` / `unsupported` / `unknown` and are
/// claimed only where verified: niri 26.04 and Hyprland 0.57.2
/// were both tested offline on the target machine (niri validate /
/// Hyprland --verify-config). niri stays primary; Hyprland is the
/// second session / gaming target (feature point 6).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositorCapability {
    pub feature: String,
    pub label: String,
    pub niri: String,
    pub hyprland: String,
    pub other: String,
    pub note: String,
}

fn cap(feature: &str, label: &str, niri: &str, hyprland: &str, note: &str) -> CompositorCapability {
    CompositorCapability {
        feature: feature.into(),
        label: label.into(),
        niri: niri.into(),
        hyprland: hyprland.into(),
        other: "unknown".into(),
        note: note.into(),
    }
}

pub fn compositor_capability_matrix() -> Vec<CompositorCapability> {
    vec![
        cap("keybinds", "Keybinds (compositor actions)", "supported", "partial",
            "Verified action list from niri 26.04 `msg action --help`; generated binds validated offline."),
        cap("launch-app", "Launch-app binds (declared name)", "supported", "supported",
            "Rendered as spawn with a single application name; no arguments, no shell."),
        cap("spawn-sh", "Shell-command binds", "unsupported", "unsupported",
            "Not representable in a rice by design, on any target."),
        cap("autostart", "Autostart applications (declared names)", "unsupported", "supported",
            "Declared application names only, never command lines. Hyprland renders hl.on(\"hyprland.start\"); niri generation is not verified, so it is carried in the model only."),
        cap("window-rules-floating", "Window rules: floating / maximized / fullscreen", "supported", "supported",
            "open-floating / open-maximized / open-fullscreen verified in default config and wiki."),
        cap("window-rules-workspace", "Window rules: open on workspace", "supported", "supported",
            "open-on-workspace verified in the official window-rules docs and validate experiment."),
        cap("window-rules-opacity", "Window rules: opacity", "supported", "supported",
            "opacity property verified in the official window-rules docs and validate experiment."),
        cap("window-rules-corner-radius", "Window rules: corner radius + clip", "supported", "partial",
            "geometry-corner-radius / clip-to-geometry verified in default config and wiki."),
        cap("layout-gaps", "Layout gaps", "supported", "supported",
            "layout { gaps } verified in default config; logical pixels, rounded."),
        cap("layout-border-focus-ring", "Border and focus ring", "supported", "partial",
            "layout border/focus-ring width and colors verified in default config; colors come from rice theme tokens."),
        cap("layout-center-focused", "Center focused column", "supported", "unsupported",
            "center-focused-column never/always/on-overflow verified in default config."),
        cap("layout-default-column-width", "Default column width", "supported", "partial",
            "default-column-width { proportion } verified in default config."),
        cap("blur", "Blur intent", "unknown", "supported",
            "Hyprland decoration.blur verified; niri rendering is not verified, carried in the model only."),
        cap("animations", "Animation tuning", "unknown", "supported",
            "Hyprland curves/leaves verified; niri rendering is not verified, carried in the model only."),
        cap("hyprland-generation", "Hyprland config generation", "unknown", "supported",
            "Lua module for Hyprland 0.57.2, offline --verify-config verified. Legacy .conf is never generated."),
    ]
}

fn kdl_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn kdl_int(value: f64) -> String {
    format!("{}", value.round() as i64)
}

fn kdl_number(value: f64) -> String {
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

/// Validate a rice against the verified niri vocabulary.
pub fn validate_rice_for_niri(rice: &RiceProject) -> Result<(), ProjectError> {
    let mut issues = rice.validate();
    if rice.compositor.target != "niri" {
        issues.push(ValidationError::new(
            "compositor.target",
            format!(
                "this adapter renders niri only, got {:?} (unknown target)",
                rice.compositor.target
            ),
        ));
    }
    for (i, bind) in rice.compositor.keybinds.iter().enumerate() {
        if niri_action_name(&bind.action).is_none() {
            issues.push(ValidationError::new(
                format!("compositor.keybinds[{i}].action"),
                format!(
                    "action {:?} is not verified on niri {TESTED_NIRI_VERSION} (unknown)",
                    bind.action
                ),
            ));
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(ProjectError::invalid(issues))
    }
}

/// Render the Studio-owned niri include file for a rice.
/// Deterministic: same rice in, same bytes out.
pub fn render_niri_rice_kdl(rice: &RiceProject) -> Result<String, ProjectError> {
    validate_rice_for_niri(rice)?;
    let comp = &rice.compositor;
    let colors = &rice.theme.tokens.colors;
    let active = colors
        .get("primary")
        .map(String::as_str)
        .unwrap_or("#9B87FF");
    let inactive = colors
        .get("border")
        .map(String::as_str)
        .unwrap_or("#343C50");
    let mut out = String::new();
    out.push_str("// Generated by ScarLiX Studio from a rice project. Settings only.\n");
    out.push_str("// Install: copy this file to ~/.config/niri/scarlix-rice.kdl and add\n");
    out.push_str("// ONE line at the END of ~/.config/niri/config.kdl:\n");
    out.push_str(&format!("//     {INCLUDE_LINE}\n"));
    out.push_str("// Studio never edits your own config. Removing the include line\n");
    out.push_str("// returns to your previous setup; niri live-reloads included files.\n");
    out.push_str(&format!(
        "// Verified against niri {TESTED_NIRI_VERSION} (offline niri validate).\n\n"
    ));

    out.push_str("layout {\n");
    out.push_str(&format!("    gaps {}\n", kdl_int(comp.gaps)));
    out.push_str(&format!(
        "    center-focused-column {}\n",
        kdl_string(comp.center_focused_column.as_str())
    ));
    if let Some(proportion) = comp.default_column_proportion {
        out.push_str(&format!(
            "    default-column-width {{ proportion {}; }}\n",
            kdl_number(proportion)
        ));
    }
    out.push_str("    focus-ring {\n");
    if comp.focus_ring_width <= 0.0 {
        out.push_str("        off\n");
    } else {
        out.push_str(&format!(
            "        width {}\n",
            kdl_int(comp.focus_ring_width)
        ));
        out.push_str(&format!("        active-color {}\n", kdl_string(active)));
        out.push_str(&format!(
            "        inactive-color {}\n",
            kdl_string(inactive)
        ));
    }
    out.push_str("    }\n");
    out.push_str("    border {\n");
    if comp.border_width <= 0.0 {
        out.push_str("        off\n");
    } else {
        out.push_str(&format!("        width {}\n", kdl_int(comp.border_width)));
        out.push_str(&format!("        active-color {}\n", kdl_string(active)));
        out.push_str(&format!(
            "        inactive-color {}\n",
            kdl_string(inactive)
        ));
    }
    out.push_str("    }\n");
    out.push_str("}\n");

    if comp.corner_radius > 0.0 {
        out.push_str("\n// Global window corner radius from the rice compositor layer.\n");
        out.push_str("window-rule {\n");
        out.push_str(&format!(
            "    geometry-corner-radius {}\n",
            kdl_int(comp.corner_radius)
        ));
        out.push_str("    clip-to-geometry true\n");
        out.push_str("}\n");
    }

    for rule in comp.window_rules.iter().filter(|r| r.enabled) {
        out.push_str(&format!("\n// {}\n", rule.label.replace('\n', " ")));
        out.push_str("window-rule {\n");
        let mut matchers = Vec::new();
        if let Some(app_id) = &rule.match_app_id {
            matchers.push(format!("app-id={}", kdl_string(app_id)));
        }
        if let Some(title) = &rule.match_title {
            matchers.push(format!("title={}", kdl_string(title)));
        }
        if !matchers.is_empty() {
            out.push_str(&format!("    match {}\n", matchers.join(" ")));
        }
        if let Some(workspace) = &rule.open_on_workspace {
            out.push_str(&format!(
                "    open-on-workspace {}\n",
                kdl_string(workspace)
            ));
        }
        if let Some(value) = rule.open_floating {
            out.push_str(&format!("    open-floating {value}\n"));
        }
        if let Some(value) = rule.open_maximized {
            out.push_str(&format!("    open-maximized {value}\n"));
        }
        if let Some(value) = rule.open_fullscreen {
            out.push_str(&format!("    open-fullscreen {value}\n"));
        }
        if let Some(opacity) = rule.opacity {
            out.push_str(&format!("    opacity {}\n", kdl_number(opacity)));
        }
        if let Some(radius) = rule.corner_radius {
            out.push_str(&format!("    geometry-corner-radius {}\n", kdl_int(radius)));
        }
        if let Some(clip) = rule.clip_to_geometry {
            out.push_str(&format!("    clip-to-geometry {clip}\n"));
        }
        out.push_str("}\n");
    }

    let binds: Vec<_> = comp.keybinds.iter().filter(|b| b.enabled).collect();
    if !binds.is_empty() {
        out.push_str("\nbinds {\n");
        for bind in binds {
            let chord = normalize_chord(&bind.chord).unwrap_or_else(|| bind.chord.clone());
            let action = niri_action_name(&bind.action).unwrap_or("close-window");
            let argument = match universal_action(&bind.action).map(|a| a.argument) {
                Some(ActionArgument::App) => {
                    format!(" {}", kdl_string(bind.app.as_deref().unwrap_or_default()))
                }
                Some(ActionArgument::Workspace) => {
                    let arg = bind.argument.as_deref().unwrap_or_default();
                    if arg.chars().all(|c| c.is_ascii_digit()) && !arg.is_empty() {
                        format!(" {arg}")
                    } else {
                        format!(" {}", kdl_string(arg))
                    }
                }
                Some(ActionArgument::Percent) | Some(ActionArgument::LayoutDirection) => {
                    format!(
                        " {}",
                        kdl_string(bind.argument.as_deref().unwrap_or_default())
                    )
                }
                _ => String::new(),
            };
            out.push_str(&format!("    {chord} {{ {action}{argument}; }}\n"));
        }
        out.push_str("}\n");
    }
    Ok(out)
}

/// Plan a niri rice export: the generated include file, the
/// universal rice model and the export manifest. Planning never
/// writes; apply is transactional (Milestone G) into a user-chosen
/// directory — never the live config directory.
pub fn plan_niri_rice_export(
    manifest: &ProjectManifest,
    rice: &RiceProject,
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let mut issues = manifest.validate();
    if let Err(e) = validate_rice_for_niri(rice) {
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
    let kdl_content = render_niri_rice_kdl(rice)?;
    let toast_kdl = render_minimize_toast_kdl();
    let toast_script = render_minimize_toast_script();
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &[
            (RICE_KDL_PATH, &content_hash(&kdl_content)),
            (TOAST_KDL_PATH, &content_hash(&toast_kdl)),
            (TOAST_SCRIPT_PATH, &content_hash(&toast_script)),
            (scarlix_core::rice::RICE_PATH, &content_hash(&rice_content)),
        ],
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    let mut warnings = vec![
        format!(
            "Install manually: copy {RICE_KDL_PATH} to ~/.config/niri/scarlix-rice.kdl and add one line at the END of ~/.config/niri/config.kdl: {INCLUDE_LINE} — Studio never edits your own config. Includes are positional and live-reloaded; removing the line returns to your previous setup. Live behavior in a running session is owner-verified only (offline validation against niri {TESTED_NIRI_VERSION})."
        ),
        "Keybinds in the include file are added after your own binds; if a chord duplicates one of yours, check the result in your session — Studio reports conflicts inside the rice, not against your existing config, which it never reads.".into(),
    ];
    if rice.compositor.blur {
        warnings.push(
            "Blur intent is carried in rice/rice.json only: no verified niri rendering is generated for it (capability unknown).".into(),
        );
    }
    warnings.push(
        "Minimize-to-toast (opt-in, Milestone X): niri has no native minimize, so the export also carries a toast KDL fragment + python helper. Nothing is enabled until you copy the script to ~/.local/bin/scarlix-minimize-to-toast (chmod +x, adjust the /home/USER path in the fragment), copy the fragment to ~/.config/niri/ and add its include line. Mod+M may conflict with your existing binds. Live behaviour is owner-verified in session.".into(),
    );
    let files = vec![
        plan_file(dest_dir, RICE_KDL_PATH, kdl_content, None, &mut warnings)?,
        plan_file(dest_dir, TOAST_KDL_PATH, toast_kdl, None, &mut warnings)?,
        plan_file(
            dest_dir,
            TOAST_SCRIPT_PATH,
            toast_script,
            None,
            &mut warnings,
        )?,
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

/// Minimize-to-toast (Milestone X). niri has no native minimize
/// (no IPC action, no window-rule property; verified against
/// the official Action list and window-rule docs, read
/// 2026-12-28 — see `docs/adapters/niri-verification.md`).
/// The toast is an emulation inspired by Rustnot/
/// Noctaliafloating (MIT): the real window shrinks to a small
/// floating card stacked at the screen edge and restores on
/// the next toggle. Studio generates its own per-window
/// implementation: a KDL fragment (binds only, absolute spawn
/// path placeholder the user adjusts) plus a python3-stdlib
/// helper script. Nothing is enabled until the user adds the
/// include line and makes the script executable.
pub const TOAST_KDL_PATH: &str = "niri/scarlix-minimize-to-toast.kdl";
pub const TOAST_SCRIPT_PATH: &str = "niri/scarlix-minimize-to-toast.py";
pub const TOAST_INCLUDE_LINE: &str = "include optional=true \"scarlix-minimize-to-toast.kdl\"";

pub fn render_minimize_toast_kdl() -> String {
    r#"// ScarLiX Studio minimize-to-toast (Milestone X), opt-in.
// niri has no native minimize; this bind toggles the focused
// window into a small floating toast card and back.
// Install: copy scarlix-minimize-to-toast.py to
// ~/.local/bin/scarlix-minimize-to-toast, chmod +x it, adjust
// the absolute path below if needed, copy this file to
// ~/.config/niri/ and add ONE line at the END of config.kdl:
//     include optional=true "scarlix-minimize-to-toast.kdl"
// Mod+M may already be bound in your config (newer niri
// defaults use it for maximize) — change the chord here if
// it conflicts. Removing the include line disables the
// feature; run `scarlix-minimize-to-toast restore-all`
// first to bring toasted windows back.

binds {
    Mod+M { spawn "/home/USER/.local/bin/scarlix-minimize-to-toast" "toggle"; }
    Mod+Shift+M { spawn "/home/USER/.local/bin/scarlix-minimize-to-toast" "restore-all"; }
}
"#
    .to_string()
}

/// The helper script. Own implementation (python3 stdlib, no
/// jq dependency); mechanism inspired by Noctaliafloating
/// (MIT). State lives in $XDG_RUNTIME_DIR so a reboot clears
/// it. All niri calls go through `niri msg` IPC.
pub fn render_minimize_toast_script() -> String {
    r##"#!/usr/bin/env python3
"""ScarLiX minimize-to-toast for niri (Milestone X).

niri has no native minimize. This helper toggles the focused
window into a small floating toast card stacked at the
bottom-left edge and restores it on the next toggle.
Mechanism inspired by Rustnot/Noctaliafloating (MIT);
this is Studio's own per-window implementation.

Usage: scarlix-minimize-to-toast toggle|restore-all
State: $XDG_RUNTIME_DIR/scarlix-toast-state.json
"""
import json
import os
import subprocess
import sys

TOAST_W = 360
TOAST_H = 120
MARGIN = 16
STEP = 28


def niri_json(*args):
    out = subprocess.run(
        ["niri", "msg", "--json", *args],
        capture_output=True, text=True, check=True,
    )
    return json.loads(out.stdout)


def niri_action(*args):
    subprocess.run(["niri", "msg", "action", *args], check=True)


def state_path():
    runtime = os.environ.get("XDG_RUNTIME_DIR") or "/tmp"
    return os.path.join(runtime, "scarlix-toast-state.json")


def load_state():
    try:
        with open(state_path(), encoding="utf-8") as fh:
            data = json.load(fh)
        return data if isinstance(data, dict) else {}
    except (OSError, ValueError):
        return {}


def save_state(state):
    if state:
        with open(state_path(), "w", encoding="utf-8") as fh:
            json.dump(state, fh)
    else:
        try:
            os.unlink(state_path())
        except OSError:
            pass


def restore(window_id, saved):
    niri_action("focus-window", "--id", str(window_id))
    if saved.get("width"):
        niri_action("set-window-width", str(int(saved["width"])))
    if saved.get("height"):
        niri_action("set-window-height", str(int(saved["height"])))
    if saved.get("is_floating"):
        if saved.get("x") is not None and saved.get("y") is not None:
            niri_action(
                "move-floating-window",
                "-x", str(int(saved["x"])), "-y", str(int(saved["y"])),
            )
    else:
        niri_action("move-window-to-tiling")


def toggle():
    focused = niri_json("focused-window")
    if not focused:
        return 0
    window_id = str(focused["id"])
    state = load_state()
    if window_id in state:
        restore(window_id, state.pop(window_id))
        save_state(state)
        return 0
    layout = focused.get("layout") or {}
    size = layout.get("window_size") or [None, None]
    pos = layout.get("tile_pos_in_workspace_view") or [None, None]
    state[window_id] = {
        "is_floating": bool(focused.get("is_floating")),
        "width": size[0],
        "height": size[1],
        "x": pos[0],
        "y": pos[1],
    }
    slot = len(state) - 1
    niri_action("focus-window", "--id", window_id)
    if not focused.get("is_floating"):
        niri_action("move-window-to-floating")
    niri_action("set-window-width", str(TOAST_W))
    niri_action("set-window-height", str(TOAST_H))
    # Stack diagonally from the bottom-left working area.
    outputs = niri_json("outputs")
    height = 900
    for output in outputs.values() if isinstance(outputs, dict) else outputs:
        logical = (output or {}).get("logical") or {}
        if logical.get("height"):
            height = logical["height"]
            break
    x = MARGIN + slot * STEP
    y = max(MARGIN, height - TOAST_H - MARGIN - slot * STEP)
    niri_action("move-floating-window", "-x", str(x), "-y", str(y))
    save_state(state)
    return 0


def restore_all():
    state = load_state()
    windows = {str(w["id"]) for w in niri_json("windows")}
    for window_id, saved in list(state.items()):
        if window_id in windows:
            restore(window_id, saved)
    save_state({})
    return 0


if __name__ == "__main__":
    command = sys.argv[1] if len(sys.argv) > 1 else "toggle"
    if command == "toggle":
        sys.exit(toggle())
    if command == "restore-all":
        sys.exit(restore_all())
    print(__doc__, file=sys.stderr)
    sys.exit(2)
"##
    .to_string()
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
    fn golden_kdl_for_minimal_rice() {
        let mut r = rice();
        r.compositor.keybinds.retain(|b| {
            ["close-window", "launch-terminal", "workspace-1"].contains(&b.id.as_str())
        });
        let kdl = render_niri_rice_kdl(&r).unwrap();
        let expected = r##"// Generated by ScarLiX Studio from a rice project. Settings only.
// Install: copy this file to ~/.config/niri/scarlix-rice.kdl and add
// ONE line at the END of ~/.config/niri/config.kdl:
//     include optional=true "scarlix-rice.kdl"
// Studio never edits your own config. Removing the include line
// returns to your previous setup; niri live-reloads included files.
// Verified against niri 26.04 (offline niri validate).

layout {
    gaps 12
    center-focused-column "never"
    default-column-width { proportion 0.5; }
    focus-ring {
        width 4
        active-color "#9B87FF"
        inactive-color "#343C50"
    }
    border {
        width 2
        active-color "#9B87FF"
        inactive-color "#343C50"
    }
}

// Global window corner radius from the rice compositor layer.
window-rule {
    geometry-corner-radius 14
    clip-to-geometry true
}

// Picture-in-Picture floats
window-rule {
    match app-id="firefox$" title="^Picture-in-Picture$"
    open-floating true
}

binds {
    Mod+Q { close-window; }
    Mod+T { spawn "alacritty"; }
    Mod+1 { focus-workspace 1; }
}
"##;
        assert_eq!(kdl, expected);
        assert_eq!(kdl, render_niri_rice_kdl(&r).unwrap());
    }

    #[test]
    fn full_template_renders_all_binds_and_rules() {
        let kdl = render_niri_rice_kdl(&rice()).unwrap();
        assert!(kdl.contains("Mod+Shift+Slash { show-hotkey-overlay; }"));
        assert!(kdl.contains("Print { screenshot; }"));
        assert!(kdl.contains("Mod+5 { focus-workspace 5; }"));
        assert!(!kdl.contains("spawn-sh"));
    }

    #[test]
    fn unknown_action_and_target_refused() {
        let mut r = rice();
        r.compositor.keybinds[0].action = "teleport-window".into();
        assert!(render_niri_rice_kdl(&r).is_err());
        let mut r = rice();
        r.compositor.target = "hyprland".into();
        let err = render_niri_rice_kdl(&r).unwrap_err();
        assert!(err.issues.iter().any(|i| i.message.contains("unknown")));
    }

    #[test]
    fn window_rule_properties_render() {
        let mut r = rice();
        r.compositor.window_rules[0].open_on_workspace = Some("chat".into());
        r.compositor.window_rules[0].opacity = Some(0.9);
        r.compositor.window_rules[0].match_app_id = Some(r"^org\.telegram\.desktop$".into());
        let kdl = render_niri_rice_kdl(&r).unwrap();
        assert!(kdl.contains(r#"match app-id="^org\\.telegram\\.desktop$""#));
        assert!(kdl.contains("open-on-workspace \"chat\""));
        assert!(kdl.contains("opacity 0.9"));
    }

    #[test]
    fn minimize_toast_is_opt_in_and_scripted() {
        let kdl = render_minimize_toast_kdl();
        assert!(kdl.contains("Mod+M"));
        assert!(kdl.contains("restore-all"));
        assert!(!kdl.contains("spawn-sh"));
        assert!(!kdl.contains("open-floating true"));
        let script = render_minimize_toast_script();
        assert!(script.starts_with("#!/usr/bin/env python3"));
        assert!(script.contains("move-window-to-floating"));
        assert!(script.contains("restore-all"));
        assert!(!script.contains("shell=True"));
    }

    #[test]
    fn capability_matrix_is_honest() {
        let matrix = compositor_capability_matrix();
        let find = |f: &str| matrix.iter().find(|c| c.feature == f).unwrap();
        assert_eq!(find("keybinds").niri, "supported");
        assert_eq!(find("spawn-sh").niri, "unsupported");
        assert_eq!(find("blur").niri, "unknown");
        assert_eq!(find("hyprland-generation").hyprland, "supported");
        assert_eq!(find("spawn-sh").hyprland, "unsupported");
        assert!(matrix.iter().all(|c| c.other == "unknown"));
    }

    #[test]
    fn plan_export_files_and_warnings() {
        let manifest = ProjectManifest::from_json(include_str!(
            "../../../examples/rices/midnight-cozy/project.sudp.json"
        ))
        .unwrap();
        let dir = std::env::temp_dir().join("scarlix-niri-rice-plan-test");
        let plan = plan_niri_rice_export(&manifest, &rice(), &dir).unwrap();
        let paths: Vec<&str> = plan
            .files
            .iter()
            .map(|f| f.relative_path.as_str())
            .collect();
        assert!(paths.contains(&RICE_KDL_PATH));
        assert!(paths.contains(&"rice/rice.json"));
        assert!(plan.warnings.iter().any(|w| w.contains(INCLUDE_LINE)));
        assert!(plan.warnings.iter().any(|w| w.contains("Blur intent")));
        assert!(paths.contains(&TOAST_KDL_PATH));
        assert!(paths.contains(&TOAST_SCRIPT_PATH));
        assert!(plan
            .warnings
            .iter()
            .any(|w| w.contains("Minimize-to-toast")));
    }
}
