//! Capture of the live Noctalia appearance (Milestone I1).
//!
//! Only verified sources are read (Noctalia 5.8.0, see
//! `docs/adapters/noctalia-verification.md`):
//! - the config directory: `NOCTALIA_CONFIG_HOME`, else
//!   `$XDG_CONFIG_HOME/noctalia`, else `~/.config/noctalia`;
//! - `[theme]` in `*.toml` there (`source`, `custom_palette`,
//!   `mode` — the documented keys);
//! - a custom palette file `palettes/<name>.json`, format
//!   `version: 2`, 15 roles per variant.
//!
//! Anything else is reported as unknown, never guessed: built-in /
//! community / wallpaper palettes are compiled in or generated, so
//! their colors are *not* readable from a verified on-disk source
//! and capture says so instead of inventing them. Legacy palette
//! format 1 (`m`-prefixed keys) and newer-than-2 formats are
//! refused the same way. Capture is read-only and never touches a
//! running session.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use scarlix_core::capture::{AppearanceVariant, CapturedAppearance};
use scarlix_core::ProjectError;

use crate::ADAPTER_ID;

const MAX_PALETTE_BYTES: u64 = 1024 * 1024;

/// Noctalia role -> SUDP token, the exact inverse of the export
/// mapping in `lib.rs`. Roles with no SUDP equivalent (`hover`,
/// `on_hover`, the `on_*` accent text colors) are reported as
/// unknown roles by the caller, not forced into a token.
const ROLE_TO_TOKEN: &[(&str, &str)] = &[
    ("primary", "primary"),
    ("secondary", "secondary"),
    ("tertiary", "accent"),
    ("error", "danger"),
    ("surface", "surface"),
    ("on_surface", "text"),
    ("surface_container", "surfaceElevated"),
    ("on_surface_variant", "textMuted"),
    ("outline_variant", "border"),
];

/// Parse a Noctalia palette JSON document (format version 2) into a
/// capture. `prefer` picks the variant when both exist; a missing
/// variant falls back to the other one with a note (documented
/// Noctalia behavior: dark serves both when light is omitted).
pub fn capture_palette_json(
    text: &str,
    label: &str,
    prefer: AppearanceVariant,
) -> Result<CapturedAppearance, ProjectError> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| {
        ProjectError::new(
            "CAPTURE_INVALID",
            format!("palette is not valid JSON ({e})"),
        )
    })?;
    // Appearance-only gate first: a palette smuggling commands is
    // refused before any color is read from it.
    let issues = scarlix_core::validate_appearance_only(&value);
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    let version = value.get("version").and_then(|v| v.as_u64());
    if version != Some(2) {
        return Err(ProjectError::new(
            "CAPTURE_UNKNOWN_FORMAT",
            format!(
                "palette format version {version:?} is not the verified version 2; \
                 legacy/newer formats are unknown to this adapter and are not guessed"
            ),
        ));
    }
    let (variant_name, variant) = match prefer {
        AppearanceVariant::Light => ("light", AppearanceVariant::Light),
        _ => ("dark", AppearanceVariant::Dark),
    };
    let other_name = if variant_name == "dark" {
        "light"
    } else {
        "dark"
    };
    let mut notes = Vec::new();
    let (used_name, used_variant, roles) = match value.get(variant_name) {
        Some(roles) => (variant_name, variant, roles),
        None => {
            match value.get(other_name) {
                Some(roles) => {
                    notes.push(format!(
                    "palette has no {variant_name} variant; captured the {other_name} variant it serves instead"
                ));
                    (
                        other_name,
                        if other_name == "dark" {
                            AppearanceVariant::Dark
                        } else {
                            AppearanceVariant::Light
                        },
                        roles,
                    )
                }
                None => return Err(ProjectError::new(
                    "CAPTURE_UNKNOWN_FORMAT",
                    "palette has neither a dark nor a light variant; nothing verified to capture",
                )),
            }
        }
    };
    let _ = used_name;
    let roles = roles.as_object().ok_or_else(|| {
        ProjectError::new("CAPTURE_INVALID", "palette variant is not a JSON object")
    })?;

    let mut colors: BTreeMap<String, String> = BTreeMap::new();
    let mut unknown_roles: Vec<String> = Vec::new();
    for (role, token) in ROLE_TO_TOKEN {
        match roles.get(*role).and_then(|v| v.as_str()) {
            Some(color) => {
                colors.insert(token.to_string(), color.to_string());
            }
            None => unknown_roles.push(role.to_string()),
        }
    }
    // Export writes SUDP background as the on_* accent text color;
    // capture reads it back from on_primary and says it is adapted.
    if let Some(background) = roles.get("on_primary").and_then(|v| v.as_str()) {
        colors.insert("background".into(), background.to_string());
        notes.push(
            "background read from on_primary (adapted: a Noctalia palette has no background role)"
                .into(),
        );
    }
    // success/warning exist only as terminal green/yellow.
    if let Some(normal) = roles
        .get("terminal")
        .and_then(|t| t.get("normal"))
        .and_then(|n| n.as_object())
    {
        if let Some(green) = normal.get("green").and_then(|v| v.as_str()) {
            colors.insert("success".into(), green.to_string());
        }
        if let Some(yellow) = normal.get("yellow").and_then(|v| v.as_str()) {
            colors.insert("warning".into(), yellow.to_string());
        }
        notes.push("success/warning read from terminal green/yellow (adapted)".into());
    }
    for role in roles.keys() {
        if role != "terminal"
            && role != "on_primary"
            && !ROLE_TO_TOKEN.iter().any(|(r, _)| r == role)
            && !unknown_roles.contains(role)
        {
            unknown_roles.push(role.clone());
        }
    }
    unknown_roles.sort();
    Ok(CapturedAppearance {
        source: ADAPTER_ID.into(),
        label: label.to_string(),
        variant: used_variant,
        colors,
        unknown_roles,
        notes,
    })
}

/// Verified config-directory resolution (docs: `NOCTALIA_CONFIG_HOME`
/// wins, then `XDG_CONFIG_HOME`, then `~/.config`).
pub fn config_dir_from_env(
    noctalia_config_home: Option<&str>,
    xdg_config_home: Option<&str>,
    home: Option<&str>,
) -> Option<PathBuf> {
    if let Some(dir) = noctalia_config_home.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    if let Some(dir) = xdg_config_home.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir).join("noctalia"));
    }
    home.filter(|v| !v.is_empty())
        .map(|dir| PathBuf::from(dir).join(".config").join("noctalia"))
}

pub fn config_dir() -> Option<PathBuf> {
    config_dir_from_env(
        std::env::var("NOCTALIA_CONFIG_HOME").ok().as_deref(),
        std::env::var("XDG_CONFIG_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    )
}

/// The `[theme]` keys capture understands. Everything else in the
/// user's TOML is ignored, not interpreted.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ThemeSelection {
    pub source: Option<String>,
    pub custom_palette: Option<String>,
    pub mode: Option<String>,
}

/// Minimal, honest `[theme]` reader: section headers and
/// `key = "string"` lines only. This is not a TOML parser and does
/// not pretend to be — unrecognized shapes yield `None` fields,
/// which capture then reports as unknown.
pub fn parse_theme_selection(toml_text: &str) -> ThemeSelection {
    let mut selection = ThemeSelection::default();
    let mut in_theme = false;
    for line in toml_text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_theme = line == "[theme]";
            continue;
        }
        if !in_theme || line.starts_with('#') {
            continue;
        }
        let Some((key, raw_value)) = line.split_once('=') else {
            continue;
        };
        let value = raw_value
            .trim()
            .trim_end_matches(',')
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_string();
        match key.trim() {
            "source" => selection.source = Some(value),
            "custom_palette" => selection.custom_palette = Some(value),
            "mode" => selection.mode = Some(value),
            _ => {}
        }
    }
    selection
}

/// Capture from a config directory. Read-only. When the selected
/// palette is not a custom file, colors are unknown (compiled-in /
/// generated) and the capture says exactly that.
pub fn capture_from_config_dir(dir: &Path) -> Result<CapturedAppearance, ProjectError> {
    if !dir.is_dir() {
        return Ok(unknown_capture(
            "no Noctalia config directory found; live appearance is unknown",
        ));
    }
    let mut selection = ThemeSelection::default();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| ProjectError::new("IO_ERROR", format!("reading {}: {e}", dir.display())))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    entries.sort();
    for path in entries {
        if let Ok(text) = std::fs::read_to_string(&path) {
            let parsed = parse_theme_selection(&text);
            if parsed.source.is_some() {
                selection.source = parsed.source;
            }
            if parsed.custom_palette.is_some() {
                selection.custom_palette = parsed.custom_palette;
            }
            if parsed.mode.is_some() {
                selection.mode = parsed.mode;
            }
        }
    }

    let prefer = match selection.mode.as_deref() {
        Some("light") => AppearanceVariant::Light,
        Some("dark") => AppearanceVariant::Dark,
        _ => AppearanceVariant::Unknown,
    };

    match selection.source.as_deref() {
        Some("custom") => {
            let Some(name) = selection.custom_palette.as_deref() else {
                return Ok(unknown_capture(
                    "[theme] source = \"custom\" but no custom_palette is set; appearance unknown",
                ));
            };
            if name.is_empty()
                || name.contains('/')
                || name.contains('\\')
                || name.contains("..")
            {
                return Err(ProjectError::new(
                    "CAPTURE_INVALID",
                    format!("custom_palette name {name:?} is not a plain palette name; refusing to follow it"),
                ));
            }
            let palette_path = dir.join("palettes").join(format!("{name}.json"));
            let metadata = std::fs::metadata(&palette_path).map_err(|e| {
                ProjectError::new(
                    "CAPTURE_NOT_FOUND",
                    format!("custom palette {name:?} cannot be read: {e}"),
                )
            })?;
            if metadata.len() > MAX_PALETTE_BYTES {
                return Err(ProjectError::new(
                    "CAPTURE_TOO_LARGE",
                    "custom palette file exceeds the 1 MiB capture limit",
                ));
            }
            let text = std::fs::read_to_string(&palette_path).map_err(|e| {
                ProjectError::new("IO_ERROR", format!("reading palette {name:?}: {e}"))
            })?;
            capture_palette_json(&text, name, prefer)
        }
        Some(other) => Ok(unknown_capture(&format!(
            "[theme] source = {other:?}: built-in/community/wallpaper palettes have no verified on-disk color source, so live colors are unknown (not guessed)"
        ))),
        None => Ok(unknown_capture(
            "no [theme] source found in the Noctalia config; live appearance is unknown",
        )),
    }
}

fn unknown_capture(note: &str) -> CapturedAppearance {
    CapturedAppearance {
        source: ADAPTER_ID.into(),
        label: "unknown".into(),
        variant: AppearanceVariant::Unknown,
        colors: BTreeMap::new(),
        unknown_roles: Vec::new(),
        notes: vec![note.to_string()],
    }
}

/// Capture the current user's live Noctalia appearance.
pub fn capture_live() -> Result<CapturedAppearance, ProjectError> {
    match config_dir() {
        Some(dir) => capture_from_config_dir(&dir),
        None => Ok(unknown_capture(
            "no HOME/XDG config location available; live appearance is unknown",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    const PALETTE: &str = include_str!("../tests/fixtures/midnight-palette.json");

    #[test]
    fn palette_round_trips_export_mapping() {
        let captured = capture_palette_json(PALETTE, "Midnight", AppearanceVariant::Dark).unwrap();
        assert_eq!(captured.colors["primary"], "#9B87FF");
        assert_eq!(captured.colors["accent"], "#F0B66A");
        assert_eq!(captured.colors["background"], "#10131C");
        assert_eq!(captured.colors["success"], "#63C995");
        assert_eq!(captured.missing_tokens(), Vec::<&str>::new());
        // hover/on_* have no SUDP token: reported, not forced.
        assert!(captured.unknown_roles.contains(&"hover".to_string()));
        assert!(captured.unknown_roles.contains(&"on_secondary".to_string()));
    }

    #[test]
    fn unknown_formats_and_commands_refused() {
        let legacy = r##"{"dark":{"mPrimary":"#FF0000"}}"##;
        let err = capture_palette_json(legacy, "x", AppearanceVariant::Dark).unwrap_err();
        assert_eq!(err.code, "CAPTURE_UNKNOWN_FORMAT");
        let evil = r##"{"version":2,"dark":{"primary":"#FF0000","command":"rm -rf /"}}"##;
        let err = capture_palette_json(evil, "x", AppearanceVariant::Dark).unwrap_err();
        assert_eq!(err.code, "PROJECT_INVALID");
    }

    #[test]
    fn config_dir_resolution_order() {
        assert_eq!(
            config_dir_from_env(Some("/n"), Some("/x"), Some("/h")),
            Some(PathBuf::from("/n"))
        );
        assert_eq!(
            config_dir_from_env(None, Some("/x"), Some("/h")),
            Some(PathBuf::from("/x/noctalia"))
        );
        assert_eq!(
            config_dir_from_env(None, None, Some("/h")),
            Some(PathBuf::from("/h/.config/noctalia"))
        );
        assert_eq!(config_dir_from_env(None, None, None), None);
    }

    #[test]
    fn theme_selection_parsed_only_from_theme_section() {
        let selection = parse_theme_selection(
            "[general]\nsource = \"nope\"\n[theme]\nsource = \"custom\"\ncustom_palette = \"Midnight\"\nmode = \"dark\"\n[bar]\nmode = \"light\"\n",
        );
        assert_eq!(selection.source.as_deref(), Some("custom"));
        assert_eq!(selection.custom_palette.as_deref(), Some("Midnight"));
        assert_eq!(selection.mode.as_deref(), Some("dark"));
    }

    #[test]
    fn capture_from_config_dir_custom_and_builtin() {
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "scarlix-noctalia-capture-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("palettes")).unwrap();
        std::fs::write(dir.join("palettes/Midnight.json"), PALETTE).unwrap();
        std::fs::write(
            dir.join("config.toml"),
            "[theme]\nsource = \"custom\"\ncustom_palette = \"Midnight\"\nmode = \"dark\"\n",
        )
        .unwrap();
        let captured = capture_from_config_dir(&dir).unwrap();
        assert_eq!(captured.label, "Midnight");
        assert_eq!(captured.colors.len(), 12);

        std::fs::write(
            dir.join("config.toml"),
            "[theme]\nsource = \"builtin\"\nbuiltin = \"Noctalia\"\n",
        )
        .unwrap();
        let captured = capture_from_config_dir(&dir).unwrap();
        assert!(captured.colors.is_empty());
        assert!(captured.notes[0].contains("unknown"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
