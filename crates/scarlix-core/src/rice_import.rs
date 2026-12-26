//! Import / rebuild an existing rice from a dotfiles directory
//! (Milestone R).
//!
//! Declarative parts are rebuilt into the universal rice model:
//! Studio's own `rice/rice.json`, a Waybar `config.jsonc`/`config`
//! plus `style.css` colors, a Caelestia `shell.json` (bar entries,
//! status icons, appearance scales, font), and simple niri KDL
//! layout values (`gaps`, border/focus-ring width, corner radius).
//! Programmable parts — Quickshell/QML shells, scripts, custom
//! modules with commands — are reported as `unknown` findings and
//! never executed, parsed as code, or guessed into the model. The
//! DMS `settings.json` schema is unverified by Studio, so its
//! presence is reported `unknown` instead of being interpreted.
//!
//! Safety: reading stays inside the chosen directory, symlinked
//! files are skipped, every file is size-capped, nothing is
//! executed, and the result is an editor draft — the source
//! dotfiles are never modified.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::rice::{rice_from_template, BarItem, BarPosition, RiceProject};
use crate::storage::ProjectError;
use crate::theme::ThemeTokens;

const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_FILES_SCANNED: usize = 400;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceImportFinding {
    /// Path relative to the imported directory.
    pub path: String,
    /// `imported`, `partial`, `unknown` or `skipped`.
    pub status: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceImportReport {
    pub rice: RiceProject,
    pub findings: Vec<RiceImportFinding>,
    /// Shell target the imported layout most closely matches.
    pub detected_target: String,
}

fn finding(path: &str, status: &str, message: impl Into<String>) -> RiceImportFinding {
    RiceImportFinding {
        path: path.to_string(),
        status: status.to_string(),
        message: message.into(),
    }
}

/// Read a file inside the import root. Symlinks, oversized files and
/// unreadable files yield `None` (reported by the caller).
fn read_inside(root: &Path, relative: &str) -> Option<String> {
    // resolve_inside refuses symlinked parent components too, not
    // just a symlinked final file (audit V14).
    let path = crate::storage::resolve_inside(root, relative).ok()?;
    crate::storage::read_string_bounded(&path, MAX_FILE_BYTES).ok()
}

fn exists_inside(root: &Path, relative: &str) -> bool {
    crate::storage::resolve_inside(root, relative)
        .map(|p| p.exists())
        .unwrap_or(false)
}

/// Waybar module name -> universal bar kind (verified module names
/// from the installed Waybar 0.16 man pages / default config).
fn waybar_kind(module: &str) -> Option<&'static str> {
    let base = module.split('#').next().unwrap_or(module);
    Some(match base {
        "niri/workspaces" | "hyprland/workspaces" | "sway/workspaces" => "workspaces",
        "niri/window" | "hyprland/window" | "sway/window" => "active_window",
        "niri/language" | "hyprland/language" | "sway/language" => "keyboard_layout",
        "clock" => "clock",
        "tray" => "tray",
        "network" => "network",
        "bluetooth" => "bluetooth",
        "pulseaudio" => "volume",
        "backlight" => "brightness",
        "battery" => "battery",
        "mpris" => "media",
        "cpu" => "cpu",
        "memory" => "ram",
        "temperature" => "temp",
        _ => return None,
    })
}

/// Strip `//` and `/* */` comments from JSONC without touching
/// string contents.
fn strip_jsonc_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '/' if chars.peek() == Some(&'/') => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = '\0';
                for next in chars.by_ref() {
                    if prev == '*' && next == '/' {
                        break;
                    }
                    prev = next;
                }
            }
            _ => out.push(c),
        }
    }
    out
}

fn unique_bar_items(
    modules: &[String],
    used: &mut BTreeSet<String>,
) -> (Vec<BarItem>, Vec<String>) {
    let mut items = Vec::new();
    let mut unknown = Vec::new();
    for module in modules {
        match waybar_kind(module) {
            Some(kind) => {
                let mut id = kind.replace('_', "-");
                let mut n = 2;
                while !used.insert(id.clone()) {
                    id = format!("{}-{n}", kind.replace('_', "-"));
                    n += 1;
                }
                items.push(BarItem {
                    id,
                    kind: kind.to_string(),
                    label: kind.replace('_', " "),
                    enabled: true,
                    settings: Default::default(),
                });
            }
            None => unknown.push(module.clone()),
        }
    }
    (items, unknown)
}

fn import_waybar(root: &Path, rice: &mut RiceProject, findings: &mut Vec<RiceImportFinding>) {
    let config_rel = ["waybar/config.jsonc", "waybar/config"]
        .into_iter()
        .find(|rel| exists_inside(root, rel));
    let Some(config_rel) = config_rel else {
        return;
    };
    let Some(text) = read_inside(root, config_rel) else {
        findings.push(finding(
            config_rel,
            "skipped",
            "Waybar config exists but is a symlink, oversized or unreadable; not imported.",
        ));
        return;
    };
    let parsed: Result<serde_json::Value, _> = serde_json::from_str(&strip_jsonc_comments(&text));
    let Ok(value) = parsed else {
        findings.push(finding(
            config_rel,
            "unknown",
            "Waybar config could not be parsed as JSONC; layout not imported.",
        ));
        return;
    };
    let bar = &mut rice.shell.bar;
    if let Some(position) = value.get("position").and_then(|v| v.as_str()) {
        bar.position = match position {
            "bottom" => BarPosition::Bottom,
            "left" => BarPosition::Left,
            "right" => BarPosition::Right,
            _ => BarPosition::Top,
        };
    }
    if let Some(height) = value
        .get("height")
        .or_else(|| value.get("width"))
        .and_then(|v| v.as_f64())
    {
        bar.thickness = height.clamp(16.0, 80.0);
    }
    if let Some(spacing) = value.get("spacing").and_then(|v| v.as_f64()) {
        bar.widget_spacing = spacing.clamp(0.0, 32.0);
    }
    if let Some(margin) = value.get("margin-top").and_then(|v| v.as_f64()) {
        bar.margin_edge = margin.clamp(0.0, 64.0);
    }
    if let Some(margin) = value.get("margin-left").and_then(|v| v.as_f64()) {
        bar.margin_ends = margin.clamp(0.0, 600.0);
    }
    let mut used = BTreeSet::new();
    let mut unknown_all = Vec::new();
    for (key, lane) in [
        ("modules-left", 0),
        ("modules-center", 1),
        ("modules-right", 2),
    ] {
        let modules: Vec<String> = value
            .get(key)
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let (items, unknown) = unique_bar_items(&modules, &mut used);
        unknown_all.extend(unknown);
        match lane {
            0 => bar.start = items,
            1 => bar.center = items,
            _ => bar.end = items,
        }
    }
    rice.shell.target = "waybar".into();
    findings.push(finding(
        config_rel,
        if unknown_all.is_empty() { "imported" } else { "partial" },
        if unknown_all.is_empty() {
            "Waybar bar layout imported (position, thickness, spacing, module lanes).".to_string()
        } else {
            format!(
                "Waybar bar layout imported; modules without a universal kind stay unknown and were not imported: {}. Custom modules are never imported (they carry commands).",
                unknown_all.join(", ")
            )
        },
    ));

    // Colors from style.css: @define-color name #hex; declarations.
    if let Some(css) = read_inside(root, "waybar/style.css") {
        let mut imported = Vec::new();
        for line in css.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("@define-color") {
                let mut parts = rest.trim().trim_end_matches(';').split_whitespace();
                if let (Some(name), Some(hex)) = (parts.next(), parts.next()) {
                    let token = match name {
                        "background" | "bg" | "base" => Some("background"),
                        "foreground" | "fg" | "text" => Some("text"),
                        "accent" | "primary" => Some("primary"),
                        "surface" => Some("surface"),
                        _ => None,
                    };
                    if let Some(token) = token {
                        if hex.starts_with('#') && hex.len() == 7 {
                            rice.theme
                                .tokens
                                .colors
                                .insert(token.to_string(), hex.to_lowercase());
                            imported.push(token);
                        }
                    }
                }
            }
        }
        if !imported.is_empty() {
            findings.push(finding(
                "waybar/style.css",
                "partial",
                format!(
                    "Imported @define-color tokens: {}. The rest of the stylesheet is presentation code and stays unknown.",
                    imported.join(", ")
                ),
            ));
        }
    }
}

/// Caelestia bar entry / status icon id -> universal kind (verified
/// ids from the official example configuration).
fn caelestia_kind(id: &str) -> Option<&'static str> {
    Some(match id {
        "logo" => "launcher",
        "workspaces" => "workspaces",
        "spacer" => "spacer",
        "activeWindow" => "active_window",
        "tray" => "tray",
        "clock" => "clock",
        "power" => "session",
        "audio" => "volume",
        "network" => "network",
        "bluetooth" => "bluetooth",
        "battery" => "battery",
        "kbLayout" => "keyboard_layout",
        "lockStatus" => "lock_keys",
        _ => return None,
    })
}

fn import_caelestia(root: &Path, rice: &mut RiceProject, findings: &mut Vec<RiceImportFinding>) {
    let rel = "caelestia/shell.json";
    if !exists_inside(root, rel) {
        return;
    }
    let Some(text) = read_inside(root, rel) else {
        findings.push(finding(
            rel,
            "skipped",
            "Caelestia shell.json exists but is a symlink, oversized or unreadable; not imported.",
        ));
        return;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        findings.push(finding(
            rel,
            "unknown",
            "Caelestia shell.json could not be parsed as JSON; not imported.",
        ));
        return;
    };
    let mut used = BTreeSet::new();
    let mut items = Vec::new();
    let mut unknown = Vec::new();
    if let Some(entries) = value
        .get("bar")
        .and_then(|b| b.get("entries"))
        .and_then(|e| e.as_array())
    {
        for entry in entries {
            let Some(id) = entry.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let enabled = entry
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            match caelestia_kind(id) {
                Some(kind) => {
                    let mut item_id = kind.replace('_', "-");
                    let mut n = 2;
                    while !used.insert(item_id.clone()) {
                        item_id = format!("{}-{n}", kind.replace('_', "-"));
                        n += 1;
                    }
                    items.push(BarItem {
                        id: item_id,
                        kind: kind.to_string(),
                        label: kind.replace('_', " "),
                        enabled,
                        settings: Default::default(),
                    });
                }
                None => unknown.push(id.to_string()),
            }
        }
    }
    if let Some(icons) = value
        .get("bar")
        .and_then(|b| b.get("statusIcons"))
        .and_then(|e| e.as_array())
    {
        for entry in icons {
            let Some(id) = entry.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let enabled = entry
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if let Some(kind) = caelestia_kind(id) {
                if items.iter().any(|i: &BarItem| i.kind == kind) {
                    continue;
                }
                let mut item_id = kind.replace('_', "-");
                let mut n = 2;
                while !used.insert(item_id.clone()) {
                    item_id = format!("{}-{n}", kind.replace('_', "-"));
                    n += 1;
                }
                items.push(BarItem {
                    id: item_id,
                    kind: kind.to_string(),
                    label: kind.replace('_', " "),
                    enabled,
                    settings: Default::default(),
                });
            }
        }
    }
    if !items.is_empty() {
        // Caelestia entries are one ordered list; spacers split the
        // lanes the same way the shell lays them out.
        let mut lanes: [Vec<BarItem>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut lane = 0;
        for item in items {
            if item.kind == "spacer" && lane < 2 {
                lane += 1;
                continue;
            }
            lanes[lane].push(item);
        }
        rice.shell.bar.start = lanes[0].clone();
        rice.shell.bar.center = lanes[1].clone();
        rice.shell.bar.end = lanes[2].clone();
    }
    if let Some(persistent) = value
        .get("bar")
        .and_then(|b| b.get("persistent"))
        .and_then(|v| v.as_bool())
    {
        rice.shell.bar.enabled = persistent;
    }
    if let Some(scale) = value
        .pointer("/appearance/rounding/scale")
        .and_then(|v| v.as_f64())
    {
        rice.shell.bar.radius = (scale * 12.0).clamp(0.0, 40.0);
    }
    if let Some(family) = value
        .pointer("/appearance/font/clock")
        .and_then(|v| v.as_str())
        .filter(|f| !f.trim().is_empty() && f.len() < 80)
    {
        rice.apps.font_family = Some(family.to_string());
    }
    rice.shell.target = "caelestia".into();
    findings.push(finding(
        rel,
        if unknown.is_empty() { "imported" } else { "partial" },
        if unknown.is_empty() {
            "Caelestia bar entries, status icons, persistence, rounding scale and font imported. Colors stay dynamic upstream and are not imported.".to_string()
        } else {
            format!(
                "Caelestia bar imported; unknown entry ids were not imported: {}. Colors stay dynamic upstream.",
                unknown.join(", ")
            )
        },
    ));
}

fn import_niri(root: &Path, rice: &mut RiceProject, findings: &mut Vec<RiceImportFinding>) {
    for rel in ["niri/scarlix-rice.kdl", "niri/config.kdl"] {
        let Some(text) = read_inside(root, rel) else {
            continue;
        };
        let mut imported = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("gaps ") {
                if let Ok(v) = rest.trim().trim_end_matches(';').parse::<f64>() {
                    rice.compositor.gaps = v.clamp(0.0, 64.0);
                    imported.push("gaps");
                }
            }
        }
        // Border / focus-ring widths live inside layout blocks; a
        // bounded scan takes the first `width N` after each marker.
        for (marker, label) in [
            ("border", "border width"),
            ("focus-ring", "focus-ring width"),
        ] {
            if let Some(pos) = text.find(marker) {
                let window = &text[pos..usize::min(text.len(), pos + 300)];
                if let Some(wpos) = window.find("width ") {
                    let digits: String = window[wpos + 6..]
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect();
                    if let Ok(v) = digits.parse::<f64>() {
                        if marker == "border" {
                            rice.compositor.border_width = v.clamp(0.0, 16.0);
                        } else {
                            rice.compositor.focus_ring_width = v.clamp(0.0, 16.0);
                        }
                        imported.push(label);
                    }
                }
            }
        }
        rice.compositor.target = "niri".into();
        findings.push(finding(
            rel,
            "partial",
            format!(
                "Imported niri layout values ({}). Keybinds and window rules are not rebuilt from KDL text; they stay unknown rather than guessed.",
                if imported.is_empty() {
                    "none found".to_string()
                } else {
                    imported.join(", ")
                }
            ),
        ));
        return;
    }
}

/// Scan for programmable shell code and unverified schemas. These
/// are reported, never interpreted.
fn scan_unknown(root: &Path, findings: &mut Vec<RiceImportFinding>) {
    if exists_inside(root, "DankMaterialShell/settings.json") {
        findings.push(finding(
            "DankMaterialShell/settings.json",
            "unknown",
            "DMS settings schema is not verified by Studio; the file is reported, not interpreted.",
        ));
    }
    let mut qml_files: Vec<PathBuf> = Vec::new();
    let mut stack = vec![root.join("quickshell")];
    let mut scanned = 0;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            scanned += 1;
            if scanned > MAX_FILES_SCANNED {
                break;
            }
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "qml") {
                qml_files.push(path);
            }
        }
    }
    if !qml_files.is_empty() {
        qml_files.sort();
        let names: Vec<String> = qml_files
            .iter()
            .take(8)
            .filter_map(|p| p.strip_prefix(root).ok())
            .map(|p| p.display().to_string())
            .collect();
        findings.push(finding(
            "quickshell/",
            "unknown",
            format!(
                "{} Quickshell QML file(s) found ({}). A programmable shell is code: it is reported, never executed or round-tripped into the model. Generate a Studio-owned shell from the rice instead (export target quickshell).",
                qml_files.len(),
                names.join(", ")
            ),
        ));
    }
}

/// Import a rice draft from a dotfiles directory. The directory is
/// only read; the result is a draft for the editor.
pub fn import_rice_from_dotfiles(
    dir: &Path,
    name: &str,
    fallback_tokens: ThemeTokens,
) -> Result<RiceImportReport, ProjectError> {
    if !dir.is_dir() {
        return Err(ProjectError::new(
            "RICE_IMPORT_DIR_INVALID",
            format!("{} is not a directory", dir.display()),
        ));
    }
    let mut findings = Vec::new();

    // Studio's own model wins outright when present and valid.
    if let Some(text) = read_inside(dir, crate::rice::RICE_PATH) {
        if let Ok(rice) = RiceProject::from_json(&text) {
            if rice.validate().is_empty() {
                let target = rice.shell.target.clone();
                findings.push(finding(
                    crate::rice::RICE_PATH,
                    "imported",
                    "Studio rice model imported as-is.",
                ));
                scan_unknown(dir, &mut findings);
                return Ok(RiceImportReport {
                    rice,
                    findings,
                    detected_target: target,
                });
            }
        }
        findings.push(finding(
            crate::rice::RICE_PATH,
            "unknown",
            "A rice/rice.json exists but did not parse/validate; rebuilding from declarative configs instead.",
        ));
    }

    let mut rice = rice_from_template("cozy-top", name, fallback_tokens)?;
    import_waybar(dir, &mut rice, &mut findings);
    import_caelestia(dir, &mut rice, &mut findings);
    import_niri(dir, &mut rice, &mut findings);
    scan_unknown(dir, &mut findings);

    if findings.is_empty() {
        findings.push(finding(
            ".",
            "unknown",
            "No recognized declarative rice config found (looked for rice/rice.json, waybar/, caelestia/shell.json, niri/, quickshell/, DankMaterialShell/). The draft is the Cozy Top template.",
        ));
    }
    let issues = rice.validate();
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    let target = rice.shell.target.clone();
    Ok(RiceImportReport {
        rice,
        findings,
        detected_target: target,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap()
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("scarlix-rice-import-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn waybar_and_caelestia_and_unknown_parts() {
        let dir = temp_dir("mixed");
        std::fs::create_dir_all(dir.join("waybar")).unwrap();
        std::fs::write(
            dir.join("waybar/config.jsonc"),
            r#"{
              // comment with "quotes"
              "position": "bottom", "height": 34, "spacing": 6,
              "modules-left": ["niri/workspaces", "custom/power"],
              "modules-center": ["clock"],
              "modules-right": ["pulseaudio", "battery", "tray"]
            }"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("waybar/style.css"),
            "@define-color background #0b0e14;\n@define-color accent #7ee0c3;\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("quickshell/mine")).unwrap();
        std::fs::write(dir.join("quickshell/mine/shell.qml"), "ShellRoot {}").unwrap();
        std::fs::create_dir_all(dir.join("DankMaterialShell")).unwrap();
        std::fs::write(dir.join("DankMaterialShell/settings.json"), "{}").unwrap();

        let report = import_rice_from_dotfiles(&dir, "Imported", tokens()).unwrap();
        assert_eq!(report.detected_target, "waybar");
        assert_eq!(report.rice.shell.bar.position, BarPosition::Bottom);
        assert_eq!(report.rice.shell.bar.thickness, 34.0);
        assert_eq!(report.rice.shell.bar.start[0].kind, "workspaces");
        assert_eq!(report.rice.shell.bar.end[0].kind, "volume");
        assert_eq!(
            report.rice.theme.tokens.colors.get("background").unwrap(),
            "#0b0e14"
        );
        assert!(report
            .findings
            .iter()
            .any(|f| f.status == "partial" && f.message.contains("custom/power")));
        assert!(report
            .findings
            .iter()
            .any(|f| f.path == "quickshell/" && f.status == "unknown"));
        assert!(report
            .findings
            .iter()
            .any(|f| f.path.starts_with("DankMaterialShell") && f.status == "unknown"));
        assert_eq!(report.rice.validate(), vec![]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn caelestia_entries_split_lanes_on_spacers() {
        let dir = temp_dir("caelestia");
        std::fs::create_dir_all(dir.join("caelestia")).unwrap();
        std::fs::write(
            dir.join("caelestia/shell.json"),
            r#"{
              "appearance": {"rounding": {"scale": 1.5}, "font": {"clock": "Rubik"}},
              "bar": {
                "persistent": false,
                "entries": [
                  {"id": "logo", "enabled": true},
                  {"id": "workspaces", "enabled": true},
                  {"id": "spacer", "enabled": true},
                  {"id": "clock", "enabled": true},
                  {"id": "spacer", "enabled": true},
                  {"id": "tray", "enabled": true},
                  {"id": "power", "enabled": true}
                ],
                "statusIcons": [
                  {"id": "network", "enabled": true},
                  {"id": "battery", "enabled": false}
                ]
              }
            }"#,
        )
        .unwrap();
        let report = import_rice_from_dotfiles(&dir, "Imported", tokens()).unwrap();
        assert_eq!(report.detected_target, "caelestia");
        assert!(!report.rice.shell.bar.enabled);
        assert_eq!(report.rice.shell.bar.start.len(), 2);
        assert_eq!(report.rice.shell.bar.center[0].kind, "clock");
        assert!(report
            .rice
            .shell
            .bar
            .end
            .iter()
            .any(|i| i.kind == "session"));
        assert!(report
            .rice
            .shell
            .bar
            .end
            .iter()
            .any(|i| i.kind == "battery" && !i.enabled));
        assert_eq!(report.rice.apps.font_family.as_deref(), Some("Rubik"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_dir_yields_template_and_unknown_finding() {
        let dir = temp_dir("empty");
        let report = import_rice_from_dotfiles(&dir, "Imported", tokens()).unwrap();
        assert_eq!(report.detected_target, "noctalia");
        assert!(report.findings.iter().any(|f| f.status == "unknown"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
