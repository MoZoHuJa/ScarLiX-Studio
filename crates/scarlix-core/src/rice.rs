//! Universal rice model (Milestone N): a desktop composition as
//! layers — shell, compositor, theme, applications — stored in
//! `rice/rice.json` inside an SUDP project (schema
//! `schemas/rice/rice-1.0.0.json`).
//!
//! Target-independent by rule (ADR-003): the model names a shell and
//! a compositor as plain identifiers and describes layout intent
//! (bar lanes, widget anchors, gaps). Adapters translate the intent
//! into a target's verified config format; nothing here knows any
//! target's file syntax. A rice is data only: validation rejects
//! command/script/exec keys anywhere, absolute paths and secrets, so
//! opening or exporting a rice never carries executable content.
//!
//! Draft discipline: the editor edits a draft copy; the live desktop
//! changes only when the user applies an export plan through the
//! transactional apply (Milestone G).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::canvas::CanvasLayer;
use crate::companion::CompanionLayer;
use crate::kiosk::KioskLayer;
use crate::material::MaterialLayer;
use crate::morph::MorphLayer;
use crate::profile::KeybindOrigin;
use crate::project::ProjectManifest;
use crate::spatial::SpatialLayer;
use crate::storage::ProjectError;
use crate::theme::ThemeTokens;
use crate::theme_engine::{
    adapter_export_manifest_json, canonical_tokens_json, content_hash, plan_file, ExportPlan,
    TokenDiff, EXPORT_MANIFEST_FILE,
};
use crate::validate::{is_supported_sudp_version, scan_secrets, ValidationError};

pub const RICE_PATH: &str = "rice/rice.json";
pub const RICE_SCHEMA_VERSION: &str = "1.0.0";

const FORBIDDEN_KEYS: &[&str] = &[
    "command",
    "commands",
    "exec",
    "execute",
    "script",
    "scripts",
    "shellcommand",
    "argv",
    "autostart",
    "spawn",
    "onclick",
    "hook",
    "hooks",
    "executable",
    "onstartup",
    "logincommand",
    "runcommand",
];

fn is_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

fn check_range(errors: &mut Vec<ValidationError>, label: &str, value: f64, min: f64, max: f64) {
    if !value.is_finite() || value < min || value > max {
        errors.push(ValidationError::new(
            label,
            format!("must be a number in [{min}, {max}], got {value}"),
        ));
    }
}

fn scan_forbidden(value: &serde_json::Value, path: &str, errors: &mut Vec<ValidationError>) {
    match value {
        serde_json::Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                scan_forbidden(item, &format!("{path}[{i}]"), errors);
            }
        }
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                let normalized: String = k
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .flat_map(|c| c.to_lowercase())
                    .collect();
                if FORBIDDEN_KEYS.contains(&normalized.as_str()) {
                    errors.push(ValidationError::new(
                        format!("{path}.{k}"),
                        "a rice is settings only; command/script keys are forbidden",
                    ));
                }
                if let Some(s) = v.as_str() {
                    if s.chars().any(|c| c.is_control()) || s.chars().count() > 512 {
                        errors.push(ValidationError::new(
                            format!("{path}.{k}"),
                            "text values must be bounded and free of control characters",
                        ));
                    }
                    if s.starts_with('/') || s.contains("://") {
                        errors.push(ValidationError::new(
                            format!("{path}.{k}"),
                            "absolute paths and URLs are forbidden in a portable rice",
                        ));
                    }
                }
                scan_forbidden(v, &format!("{path}.{k}"), errors);
            }
        }
        _ => {}
    }
}

fn validate_keybinds(binds: &[RiceKeybind], errors: &mut Vec<ValidationError>) {
    let mut ids: Vec<&str> = Vec::new();
    for (i, bind) in binds.iter().enumerate() {
        let at = format!("compositor.keybinds[{i}]");
        if !is_slug(&bind.id) {
            errors.push(ValidationError::new(
                format!("{at}.id"),
                format!("invalid keybind id {:?}", bind.id),
            ));
        }
        if ids.contains(&bind.id.as_str()) {
            errors.push(ValidationError::new(
                format!("{at}.id"),
                format!("duplicate keybind id {:?}", bind.id),
            ));
        }
        ids.push(&bind.id);
        if normalize_chord(&bind.chord).is_none() {
            errors.push(ValidationError::new(
                format!("{at}.chord"),
                format!(
                    "invalid chord {:?} (modifiers Mod/Super/Ctrl/Alt/Shift plus one key name)",
                    bind.chord
                ),
            ));
        }
        match universal_action(&bind.action) {
            None => errors.push(ValidationError::new(
                format!("{at}.action"),
                format!(
                    "unknown universal action {:?}; shell/spawn commands are not representable",
                    bind.action
                ),
            )),
            Some(action) => match action.argument {
                ActionArgument::None => {
                    if bind.argument.is_some() || bind.app.is_some() {
                        errors.push(ValidationError::new(
                            format!("{at}.argument"),
                            format!("action {:?} takes no argument", bind.action),
                        ));
                    }
                }
                ActionArgument::App => {
                    match &bind.app {
                        Some(app) if is_plain_app_name(app) => {}
                        _ => errors.push(ValidationError::new(
                            format!("{at}.app"),
                            "launch-app needs a plain declared application name, never a command line, arguments or a path",
                        )),
                    }
                    if bind.argument.is_some() {
                        errors.push(ValidationError::new(
                            format!("{at}.argument"),
                            "launch-app takes an app name, not an argument",
                        ));
                    }
                }
                kind => {
                    if bind.app.is_some() {
                        errors.push(ValidationError::new(
                            format!("{at}.app"),
                            format!("action {:?} takes no app name", bind.action),
                        ));
                    }
                    let ok = match (&bind.argument, kind) {
                        (Some(arg), ActionArgument::Workspace) => {
                            arg.parse::<u32>()
                                .map(|n| (1..=99).contains(&n))
                                .unwrap_or(false)
                                || is_slug(arg)
                        }
                        (Some(arg), ActionArgument::Percent) => {
                            let digits = arg
                                .strip_suffix('%')
                                .map(|s| s.strip_prefix(['+', '-']).unwrap_or(s));
                            matches!(digits, Some(d) if !d.is_empty()
                                && d.chars().all(|c| c.is_ascii_digit())
                                && d.parse::<u32>().map(|n| n <= 200).unwrap_or(false))
                        }
                        (Some(arg), ActionArgument::LayoutDirection) => {
                            arg == "next" || arg == "prev"
                        }
                        _ => false,
                    };
                    if !ok {
                        errors.push(ValidationError::new(
                            format!("{at}.argument"),
                            format!("invalid or missing argument for action {:?}", bind.action),
                        ));
                    }
                }
            },
        }
    }
    for conflict in keybind_conflicts(binds) {
        errors.push(ValidationError::new(
            "compositor.keybinds",
            format!(
                "keybind conflict: chord {} is bound {} times ({})",
                conflict.chord,
                conflict.ids.len(),
                conflict.ids.join(", ")
            ),
        ));
    }
}

fn validate_window_rules(rules: &[RiceWindowRule], errors: &mut Vec<ValidationError>) {
    let mut ids: Vec<&str> = Vec::new();
    for (i, rule) in rules.iter().enumerate() {
        let at = format!("compositor.windowRules[{i}]");
        if !is_slug(&rule.id) {
            errors.push(ValidationError::new(
                format!("{at}.id"),
                format!("invalid window rule id {:?}", rule.id),
            ));
        }
        if ids.contains(&rule.id.as_str()) {
            errors.push(ValidationError::new(
                format!("{at}.id"),
                format!("duplicate window rule id {:?}", rule.id),
            ));
        }
        ids.push(&rule.id);
        if rule.label.trim().is_empty() {
            errors.push(ValidationError::new(format!("{at}.label"), "required"));
        }
        for (field, pattern) in [
            ("matchAppId", &rule.match_app_id),
            ("matchTitle", &rule.match_title),
        ] {
            if let Some(pattern) = pattern {
                if pattern.trim().is_empty()
                    || pattern.len() > 200
                    || pattern.contains(['"', '\n', '\r', '\0'])
                    || pattern.starts_with('/')
                    || pattern.contains("://")
                {
                    errors.push(ValidationError::new(
                        format!("{at}.{field}"),
                        "match pattern must be a bounded regular expression without quotes, paths or URLs",
                    ));
                }
            }
        }
        if let Some(workspace) = &rule.open_on_workspace {
            if !is_slug(workspace) {
                errors.push(ValidationError::new(
                    format!("{at}.openOnWorkspace"),
                    format!("invalid workspace name {workspace:?}"),
                ));
            }
        }
        if let Some(opacity) = rule.opacity {
            check_range(errors, &format!("{at}.opacity"), opacity, 0.0, 1.0);
        }
        if let Some(radius) = rule.corner_radius {
            check_range(errors, &format!("{at}.cornerRadius"), radius, 0.0, 100.0);
        }
        if !rule.has_property() {
            errors.push(ValidationError::new(
                at,
                "a window rule must set at least one property",
            ));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarPosition {
    Top,
    Bottom,
    Left,
    Right,
}

impl BarPosition {
    pub fn as_str(&self) -> &'static str {
        match self {
            BarPosition::Top => "top",
            BarPosition::Bottom => "bottom",
            BarPosition::Left => "left",
            BarPosition::Right => "right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarForm {
    Strip,
    Floating,
    Pills,
    Framed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarItem {
    /// Unique instance id inside the rice (editor identity).
    pub id: String,
    /// Generic widget kind, e.g. `clock`. Adapters map kinds to
    /// their verified widget names and reject unknown kinds.
    pub kind: String,
    pub label: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Adapter-checked settings (allowlisted per target), e.g. the
    /// explicit opt-in weather location (point 12). Empty for most
    /// kinds; omitted from JSON then, so older rices round-trip.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, serde_json::Value>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarLayout {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub position: BarPosition,
    pub form: BarForm,
    pub thickness: f64,
    pub margin_ends: f64,
    pub margin_edge: f64,
    pub padding: f64,
    pub widget_spacing: f64,
    pub radius: f64,
    pub background_opacity: f64,
    #[serde(default)]
    pub capsule: bool,
    #[serde(default)]
    pub start: Vec<BarItem>,
    #[serde(default)]
    pub center: Vec<BarItem>,
    #[serde(default)]
    pub end: Vec<BarItem>,
}

impl BarLayout {
    pub fn lanes(&self) -> [(&'static str, &Vec<BarItem>); 3] {
        [
            ("start", &self.start),
            ("center", &self.center),
            ("end", &self.end),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl WidgetAnchor {
    pub fn as_str(&self) -> &'static str {
        match self {
            WidgetAnchor::TopLeft => "top-left",
            WidgetAnchor::TopCenter => "top-center",
            WidgetAnchor::TopRight => "top-right",
            WidgetAnchor::CenterLeft => "center-left",
            WidgetAnchor::Center => "center",
            WidgetAnchor::CenterRight => "center-right",
            WidgetAnchor::BottomLeft => "bottom-left",
            WidgetAnchor::BottomCenter => "bottom-center",
            WidgetAnchor::BottomRight => "bottom-right",
        }
    }

    /// Anchor point as a fraction of the plate size.
    pub fn fraction(&self) -> (f64, f64) {
        match self {
            WidgetAnchor::TopLeft => (0.0, 0.0),
            WidgetAnchor::TopCenter => (0.5, 0.0),
            WidgetAnchor::TopRight => (1.0, 0.0),
            WidgetAnchor::CenterLeft => (0.0, 0.5),
            WidgetAnchor::Center => (0.5, 0.5),
            WidgetAnchor::CenterRight => (1.0, 0.5),
            WidgetAnchor::BottomLeft => (0.0, 1.0),
            WidgetAnchor::BottomCenter => (0.5, 1.0),
            WidgetAnchor::BottomRight => (1.0, 1.0),
        }
    }
}

/// One desktop/lock widget instance. `cx`/`cy` are the center in
/// logical pixels on the reference plate; the anchor records the
/// editor intent so a layout can be re-anchored on another size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceWidget {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub anchor: WidgetAnchor,
    pub cx: f64,
    pub cy: f64,
    /// 0 = auto-fit content.
    #[serde(default)]
    pub box_width: f64,
    #[serde(default)]
    pub box_height: f64,
    #[serde(default)]
    pub rotation_degrees: f64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Adapter-checked settings (allowlisted per target).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellLayer {
    /// Shell identifier, e.g. `noctalia`. Plain data; the adapter
    /// registry decides what can actually be generated.
    pub target: String,
    pub bar: BarLayout,
    #[serde(default)]
    pub desktop_widgets: Vec<RiceWidget>,
    #[serde(default)]
    pub lock_widgets: Vec<RiceWidget>,
}

/// What an action argument means in the universal model. Adapters
/// map universal actions to their verified vocabulary and refuse
/// anything they cannot render (Milestone P).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionArgument {
    None,
    /// Workspace index (1..=99) or plain workspace name.
    Workspace,
    /// Signed or absolute percentage, e.g. `-10%`, `+10%`, `50%`.
    Percent,
    /// `next` or `prev` (keyboard layout cycling).
    LayoutDirection,
    /// A declared application name only — never a command line.
    App,
}

/// One universal compositor action the editor may offer. The list is
/// generic window-manager intent; whether a target can render an
/// action is the adapter's verified allowlist, not this list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UniversalAction {
    pub id: &'static str,
    pub label: &'static str,
    pub argument: ActionArgument,
}

macro_rules! actions {
    ($($id:literal => $label:literal),* $(,)?) => {
        &[$(UniversalAction { id: $id, label: $label, argument: ActionArgument::None }),*]
    };
}

/// Universal actions with no argument.
pub const UNIVERSAL_ACTIONS: &[UniversalAction] = actions! {
    "close-window" => "Close window",
    "fullscreen-window" => "Fullscreen window",
    "toggle-windowed-fullscreen" => "Toggle windowed fullscreen",
    "maximize-column" => "Maximize column",
    "maximize-window-to-edges" => "Maximize window to edges",
    "expand-column-to-available-width" => "Expand column to available width",
    "focus-column-left" => "Focus column left",
    "focus-column-right" => "Focus column right",
    "focus-column-first" => "Focus first column",
    "focus-column-last" => "Focus last column",
    "focus-window-down" => "Focus window down",
    "focus-window-up" => "Focus window up",
    "focus-window-or-workspace-down" => "Focus window or workspace down",
    "focus-window-or-workspace-up" => "Focus window or workspace up",
    "focus-workspace-down" => "Focus workspace down",
    "focus-workspace-up" => "Focus workspace up",
    "focus-workspace-previous" => "Focus previous workspace",
    "focus-monitor-left" => "Focus monitor left",
    "focus-monitor-right" => "Focus monitor right",
    "focus-monitor-down" => "Focus monitor down",
    "focus-monitor-up" => "Focus monitor up",
    "move-column-left" => "Move column left",
    "move-column-right" => "Move column right",
    "move-column-to-first" => "Move column to first",
    "move-column-to-last" => "Move column to last",
    "move-window-down" => "Move window down",
    "move-window-up" => "Move window up",
    "move-column-to-workspace-down" => "Move column to workspace down",
    "move-column-to-workspace-up" => "Move column to workspace up",
    "move-window-to-workspace-down" => "Move window to workspace down",
    "move-window-to-workspace-up" => "Move window to workspace up",
    "move-workspace-down" => "Move workspace down",
    "move-workspace-up" => "Move workspace up",
    "consume-or-expel-window-left" => "Consume or expel window left",
    "consume-or-expel-window-right" => "Consume or expel window right",
    "consume-window-into-column" => "Consume window into column",
    "expel-window-from-column" => "Expel window from column",
    "swap-window-left" => "Swap window left",
    "swap-window-right" => "Swap window right",
    "toggle-column-tabbed-display" => "Toggle tabbed column display",
    "center-column" => "Center column",
    "center-window" => "Center window",
    "center-visible-columns" => "Center visible columns",
    "switch-preset-column-width" => "Switch preset column width",
    "switch-preset-column-width-back" => "Switch preset column width back",
    "switch-preset-window-height" => "Switch preset window height",
    "switch-preset-window-height-back" => "Switch preset window height back",
    "reset-window-height" => "Reset window height",
    "toggle-window-floating" => "Toggle window floating",
    "move-window-to-floating" => "Move window to floating",
    "move-window-to-tiling" => "Move window to tiling",
    "switch-focus-between-floating-and-tiling" => "Switch focus floating/tiling",
    "toggle-overview" => "Toggle overview",
    "open-overview" => "Open overview",
    "close-overview" => "Close overview",
    "screenshot" => "Screenshot (interactive)",
    "screenshot-screen" => "Screenshot screen",
    "screenshot-window" => "Screenshot window",
    "show-hotkey-overlay" => "Show hotkey overlay",
    "toggle-keyboard-shortcuts-inhibit" => "Toggle shortcuts inhibitor",
    "power-off-monitors" => "Power off monitors",
    "power-on-monitors" => "Power on monitors",
    "quit" => "Quit compositor",
};

/// Universal actions that carry one typed argument.
pub const UNIVERSAL_ARGUMENT_ACTIONS: &[UniversalAction] = &[
    UniversalAction {
        id: "focus-workspace",
        label: "Focus workspace",
        argument: ActionArgument::Workspace,
    },
    UniversalAction {
        id: "move-column-to-workspace",
        label: "Move column to workspace",
        argument: ActionArgument::Workspace,
    },
    UniversalAction {
        id: "move-window-to-workspace",
        label: "Move window to workspace",
        argument: ActionArgument::Workspace,
    },
    UniversalAction {
        id: "set-column-width",
        label: "Set column width",
        argument: ActionArgument::Percent,
    },
    UniversalAction {
        id: "set-window-height",
        label: "Set window height",
        argument: ActionArgument::Percent,
    },
    UniversalAction {
        id: "switch-layout",
        label: "Switch keyboard layout",
        argument: ActionArgument::LayoutDirection,
    },
    UniversalAction {
        id: "launch-app",
        label: "Launch application (declared name only)",
        argument: ActionArgument::App,
    },
];

pub fn universal_action(id: &str) -> Option<UniversalAction> {
    UNIVERSAL_ACTIONS
        .iter()
        .chain(UNIVERSAL_ARGUMENT_ACTIONS.iter())
        .find(|a| a.id == id)
        .copied()
}

const MODIFIERS: &[&str] = &["Mod", "Super", "Ctrl", "Alt", "Shift"];

/// Canonical chord form for conflict detection: modifiers in a fixed
/// order with canonical casing, key name verbatim (XKB names are
/// case-sensitive). `None` when the chord is malformed.
pub fn normalize_chord(chord: &str) -> Option<String> {
    let chord = chord.trim();
    if chord.is_empty() || chord.chars().any(char::is_whitespace) {
        return None;
    }
    let parts: Vec<&str> = chord.split('+').collect();
    if parts.iter().any(|p| p.is_empty()) || parts.len() > MODIFIERS.len() + 1 {
        return None;
    }
    let (key, mods) = parts.split_last()?;
    if key.is_empty()
        || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || MODIFIERS.iter().any(|m| m.eq_ignore_ascii_case(key))
    {
        return None;
    }
    let mut canonical: Vec<&str> = Vec::new();
    for part in mods {
        let found = MODIFIERS.iter().find(|m| m.eq_ignore_ascii_case(part))?;
        if canonical.contains(found) {
            return None;
        }
        canonical.push(found);
    }
    canonical.sort_by_key(|m| MODIFIERS.iter().position(|x| x == m).unwrap_or(usize::MAX));
    let mut out = canonical.join("+");
    if !out.is_empty() {
        out.push('+');
    }
    out.push_str(key);
    Some(out)
}

fn is_plain_app_name(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !value.starts_with(['-', '.'])
}

/// One keybind: a chord bound to a universal action. `launch-app`
/// carries a declared application name in `app` — a single program
/// name, never a shell command, arguments or a path (Milestone P
/// decision: spawn-sh and argv are not representable in a rice).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceKeybind {
    pub id: String,
    pub chord: String,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argument: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// User binds survive theme/shell changes (Milestone L3 rule,
    /// applied to the rice compositor layer in Milestone P).
    #[serde(default = "default_origin")]
    pub origin: KeybindOrigin,
}

fn default_origin() -> KeybindOrigin {
    KeybindOrigin::User
}

/// Duplicate enabled chords in a keybind set.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeybindConflict {
    pub chord: String,
    pub ids: Vec<String>,
}

pub fn keybind_conflicts(binds: &[RiceKeybind]) -> Vec<KeybindConflict> {
    let mut groups: Vec<KeybindConflict> = Vec::new();
    for bind in binds.iter().filter(|b| b.enabled) {
        let Some(chord) = normalize_chord(&bind.chord) else {
            continue;
        };
        if let Some(group) = groups.iter_mut().find(|g| g.chord == chord) {
            group.ids.push(bind.id.clone());
        } else {
            groups.push(KeybindConflict {
                chord,
                ids: vec![bind.id.clone()],
            });
        }
    }
    groups.retain(|g| g.ids.len() > 1);
    groups
}

/// Merge incoming (theme/shell default) rice keybinds under the
/// user's, exactly like the L3 profile merge: a user chord always
/// wins and the shadowed incoming bind is reported, never applied.
pub fn merge_rice_keybinds(
    user: &[RiceKeybind],
    incoming: &[RiceKeybind],
) -> (Vec<RiceKeybind>, Vec<String>) {
    let mut effective: Vec<RiceKeybind> = Vec::new();
    for bind in user {
        let chord = normalize_chord(&bind.chord);
        if !effective
            .iter()
            .any(|b| normalize_chord(&b.chord) == chord && chord.is_some())
        {
            effective.push(bind.clone());
        }
    }
    let mut shadowed = Vec::new();
    for bind in incoming {
        let chord = normalize_chord(&bind.chord);
        if chord.is_some() && effective.iter().any(|b| normalize_chord(&b.chord) == chord) {
            shadowed.push(bind.id.clone());
        } else {
            effective.push(bind.clone());
        }
    }
    (effective, shadowed)
}

/// One window rule: match by application id and/or title pattern,
/// then apply the set properties. Patterns are regular expressions
/// in the target's sense; the model only bounds their shape (no
/// quotes, newlines, paths or URLs) — adapters render them verbatim.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceWindowRule {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_app_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_floating: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_on_workspace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_maximized: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_fullscreen: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_to_geometry: Option<bool>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl RiceWindowRule {
    fn has_property(&self) -> bool {
        self.open_floating.is_some()
            || self.open_on_workspace.is_some()
            || self.open_maximized.is_some()
            || self.open_fullscreen.is_some()
            || self.opacity.is_some()
            || self.corner_radius.is_some()
            || self.clip_to_geometry.is_some()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CenterFocusedColumn {
    #[default]
    Never,
    Always,
    OnOverflow,
}

impl CenterFocusedColumn {
    pub fn as_str(&self) -> &'static str {
        match self {
            CenterFocusedColumn::Never => "never",
            CenterFocusedColumn::Always => "always",
            CenterFocusedColumn::OnOverflow => "on-overflow",
        }
    }
}

fn default_layout() -> String {
    "dwindle".into()
}

fn default_focus_ring_width() -> f64 {
    4.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositorLayer {
    pub target: String,
    pub gaps: f64,
    pub border_width: f64,
    pub corner_radius: f64,
    #[serde(default = "default_true")]
    pub blur: bool,
    #[serde(default = "default_focus_ring_width")]
    pub focus_ring_width: f64,
    #[serde(default)]
    pub center_focused_column: CenterFocusedColumn,
    /// Default new-column width as a fraction of the output, if set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_column_proportion: Option<f64>,
    /// Tiling layout intent: `dwindle`, `master`, `scrolling` or
    /// `monocle` (Hyprland vocabulary; niri ignores it).
    #[serde(default = "default_layout")]
    pub layout: String,
    /// Animation intent (Hyprland renders curves/leaves; niri
    /// carries it only).
    #[serde(default = "default_true")]
    pub animations: bool,
    /// Autostart application names only — never command lines,
    /// arguments or paths. Adapters with a verified autostart
    /// mechanism render them; others carry them in the model.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub autostart_apps: Vec<String>,
    /// Gaming preset intent (tearing/immediate rules where the
    /// target verifies them; default off, tearing is experimental).
    #[serde(default)]
    pub gaming: bool,
    #[serde(default)]
    pub keybinds: Vec<RiceKeybind>,
    #[serde(default)]
    pub window_rules: Vec<RiceWindowRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeLayer {
    /// The one source of truth every adapter renders from.
    pub tokens: ThemeTokens,
    /// `dark`, `light` or `both`.
    pub variant: String,
    pub palette_name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppsLayer {
    /// Application names only — never command lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiceProject {
    pub schema_version: String,
    pub name: String,
    /// Reference plate the widget coordinates were laid out on.
    pub plate_width: f64,
    pub plate_height: f64,
    pub shell: ShellLayer,
    pub compositor: CompositorLayer,
    pub theme: ThemeLayer,
    #[serde(default)]
    pub apps: AppsLayer,
    /// Free-canvas layout (Milestone S). Absent in rices written
    /// before the canvas existed; omitted from JSON then, so older
    /// rices round-trip byte-identically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas: Option<CanvasLayer>,
    /// Glass material and motion tokens (Milestone T). Absent in
    /// older rices, like `canvas`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<MaterialLayer>,
    /// Morph surfaces and Scenes (Milestone U). Absent in older
    /// rices, like `canvas`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morph: Option<MorphLayer>,
    /// Kiosk / companion deck for external devices (Milestone
    /// Z1). Registered action ids only, never payloads. Absent in
    /// older rices, like `canvas`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kiosk: Option<KioskLayer>,
    /// Spatial desktop runtime (Milestone Y): zoom overview,
    /// topic spaces, pins, sleeping shader wallpaper. Absent in
    /// older rices, like `canvas`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial: Option<SpatialLayer>,
    /// Companion deck and advanced effects (Milestone Z):
    /// phone/tablet deck pages, audio-reactive widgets,
    /// elastic drag, Lottie widgets. Action ids only, no
    /// server. Absent in older rices, like `canvas`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion: Option<CompanionLayer>,
}

impl RiceProject {
    pub fn from_json(text: &str) -> Result<Self, ValidationError> {
        serde_json::from_str(text)
            .map_err(|e| ValidationError::new("rice", format!("invalid JSON ({e})")))
    }

    /// Semantic validation mirroring the JSON Schema. Empty = valid.
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if !is_supported_sudp_version(&self.schema_version) {
            errors.push(ValidationError::new(
                "schemaVersion",
                format!(
                    "unsupported rice schema version {:?} (major 1 required)",
                    self.schema_version
                ),
            ));
        }
        if !crate::validate::is_safe_text(&self.name, 128) {
            errors.push(ValidationError::new(
                "name",
                "required, bounded, no control characters",
            ));
        }
        // Count limits (audit V12): a rice is a desktop layout, not
        // an unbounded list.
        for (label, count) in [
            ("shell.bar.start", self.shell.bar.start.len()),
            ("shell.bar.center", self.shell.bar.center.len()),
            ("shell.bar.end", self.shell.bar.end.len()),
            ("shell.desktopWidgets", self.shell.desktop_widgets.len()),
            ("shell.lockWidgets", self.shell.lock_widgets.len()),
            ("compositor.keybinds", self.compositor.keybinds.len()),
            ("compositor.windowRules", self.compositor.window_rules.len()),
        ] {
            if count > 256 {
                errors.push(ValidationError::new(
                    label,
                    format!("at most 256 entries allowed, got {count}"),
                ));
            }
        }
        check_range(&mut errors, "plateWidth", self.plate_width, 320.0, 16384.0);
        check_range(
            &mut errors,
            "plateHeight",
            self.plate_height,
            240.0,
            16384.0,
        );

        if !is_slug(&self.shell.target) {
            errors.push(ValidationError::new(
                "shell.target",
                format!("invalid shell identifier {:?}", self.shell.target),
            ));
        }
        let bar = &self.shell.bar;
        check_range(
            &mut errors,
            "shell.bar.thickness",
            bar.thickness,
            16.0,
            160.0,
        );
        check_range(
            &mut errors,
            "shell.bar.marginEnds",
            bar.margin_ends,
            0.0,
            2000.0,
        );
        check_range(
            &mut errors,
            "shell.bar.marginEdge",
            bar.margin_edge,
            0.0,
            500.0,
        );
        check_range(&mut errors, "shell.bar.padding", bar.padding, 0.0, 200.0);
        check_range(
            &mut errors,
            "shell.bar.widgetSpacing",
            bar.widget_spacing,
            0.0,
            100.0,
        );
        check_range(&mut errors, "shell.bar.radius", bar.radius, 0.0, 100.0);
        check_range(
            &mut errors,
            "shell.bar.backgroundOpacity",
            bar.background_opacity,
            0.0,
            1.0,
        );

        let mut ids: Vec<&str> = Vec::new();
        for (lane, items) in bar.lanes() {
            for (i, item) in items.iter().enumerate() {
                let at = format!("shell.bar.{lane}[{i}]");
                if !is_slug(&item.id) {
                    errors.push(ValidationError::new(
                        format!("{at}.id"),
                        format!("invalid instance id {:?}", item.id),
                    ));
                }
                if !is_slug(&item.kind) {
                    errors.push(ValidationError::new(
                        format!("{at}.kind"),
                        format!("invalid widget kind {:?}", item.kind),
                    ));
                }
                if !crate::validate::is_safe_text(&item.label, 128) {
                    errors.push(ValidationError::new(
                        format!("{at}.label"),
                        "required, bounded, no control characters",
                    ));
                }
                if ids.contains(&item.id.as_str()) {
                    errors.push(ValidationError::new(
                        format!("{at}.id"),
                        format!("duplicate instance id {:?}", item.id),
                    ));
                }
                ids.push(&item.id);
                if item.settings.len() > 16 {
                    errors.push(ValidationError::new(
                        format!("{at}.settings"),
                        "at most 16 settings allowed",
                    ));
                }
                // Weather is opt-in only: a configured source must
                // carry valid explicit coordinates, and coordinates
                // without a named source are rejected so no shell
                // can guess a location or call the network silently.
                if item.kind == "weather" && !item.settings.is_empty() {
                    let has_source = item.settings.contains_key("weatherSource");
                    let has_coords = item.settings.contains_key("latitude")
                        || item.settings.contains_key("longitude");
                    if (has_source || has_coords)
                        && crate::live_data::WeatherConfig::from_settings(&item.settings).is_none()
                    {
                        errors.push(ValidationError::new(
                            format!("{at}.settings"),
                            "weather needs weatherSource \"open-meteo\" with latitude in [-90, 90] and longitude in [-180, 180]",
                        ));
                    }
                }
            }
        }
        for (group, widgets) in [
            ("desktopWidgets", &self.shell.desktop_widgets),
            ("lockWidgets", &self.shell.lock_widgets),
        ] {
            for (i, w) in widgets.iter().enumerate() {
                let at = format!("shell.{group}[{i}]");
                if !is_slug(&w.id) {
                    errors.push(ValidationError::new(
                        format!("{at}.id"),
                        format!("invalid instance id {:?}", w.id),
                    ));
                }
                if !is_slug(&w.kind) {
                    errors.push(ValidationError::new(
                        format!("{at}.kind"),
                        format!("invalid widget kind {:?}", w.kind),
                    ));
                }
                if !crate::validate::is_safe_text(&w.label, 128) {
                    errors.push(ValidationError::new(
                        format!("{at}.label"),
                        "required, bounded, no control characters",
                    ));
                }
                if w.settings.len() > 64 {
                    errors.push(ValidationError::new(
                        format!("{at}.settings"),
                        "at most 64 settings allowed",
                    ));
                }
                check_range(
                    &mut errors,
                    &format!("{at}.cx"),
                    w.cx,
                    0.0,
                    self.plate_width,
                );
                check_range(
                    &mut errors,
                    &format!("{at}.cy"),
                    w.cy,
                    0.0,
                    self.plate_height,
                );
                check_range(
                    &mut errors,
                    &format!("{at}.boxWidth"),
                    w.box_width,
                    0.0,
                    4096.0,
                );
                check_range(
                    &mut errors,
                    &format!("{at}.boxHeight"),
                    w.box_height,
                    0.0,
                    4096.0,
                );
                check_range(
                    &mut errors,
                    &format!("{at}.rotationDegrees"),
                    w.rotation_degrees,
                    -360.0,
                    360.0,
                );
                if ids.contains(&w.id.as_str()) {
                    errors.push(ValidationError::new(
                        format!("{at}.id"),
                        format!("duplicate instance id {:?}", w.id),
                    ));
                }
                ids.push(&w.id);
            }
        }

        if !is_slug(&self.compositor.target) {
            errors.push(ValidationError::new(
                "compositor.target",
                format!("invalid compositor identifier {:?}", self.compositor.target),
            ));
        }
        check_range(
            &mut errors,
            "compositor.gaps",
            self.compositor.gaps,
            0.0,
            200.0,
        );
        check_range(
            &mut errors,
            "compositor.borderWidth",
            self.compositor.border_width,
            0.0,
            32.0,
        );
        check_range(
            &mut errors,
            "compositor.cornerRadius",
            self.compositor.corner_radius,
            0.0,
            100.0,
        );
        check_range(
            &mut errors,
            "compositor.focusRingWidth",
            self.compositor.focus_ring_width,
            0.0,
            32.0,
        );
        if let Some(proportion) = self.compositor.default_column_proportion {
            check_range(
                &mut errors,
                "compositor.defaultColumnProportion",
                proportion,
                0.05,
                1.0,
            );
        }
        if !["dwindle", "master", "scrolling", "monocle"].contains(&self.compositor.layout.as_str())
        {
            errors.push(ValidationError::new(
                "compositor.layout",
                format!(
                    "must be dwindle, master, scrolling or monocle, got {:?}",
                    self.compositor.layout
                ),
            ));
        }
        if self.compositor.autostart_apps.len() > 32 {
            errors.push(ValidationError::new(
                "compositor.autostart_apps",
                "at most 32 autostart applications",
            ));
        }
        for (i, app) in self.compositor.autostart_apps.iter().enumerate() {
            if !is_plain_app_name(app) {
                errors.push(ValidationError::new(
                    format!("compositor.autostart_apps[{i}]"),
                    "must be a plain application name, never a command line, flags or a path",
                ));
            }
        }
        validate_keybinds(&self.compositor.keybinds, &mut errors);
        validate_window_rules(&self.compositor.window_rules, &mut errors);

        errors.extend(
            self.theme
                .tokens
                .validate()
                .into_iter()
                .map(|e| ValidationError::new(format!("theme.tokens.{}", e.path), e.message)),
        );
        if !["dark", "light", "both"].contains(&self.theme.variant.as_str()) {
            errors.push(ValidationError::new(
                "theme.variant",
                format!("must be dark, light or both, got {:?}", self.theme.variant),
            ));
        }
        if !crate::validate::is_safe_text(&self.theme.palette_name, 128) {
            errors.push(ValidationError::new(
                "theme.paletteName",
                "required, bounded, no control characters",
            ));
        }
        // Terminal/launcher are plain app names (no spaces/flags);
        // font family is bounded safe text (audit V12).
        for (label, value) in [
            ("apps.terminal", &self.apps.terminal),
            ("apps.launcher", &self.apps.launcher),
        ] {
            if let Some(v) = value {
                if !is_plain_app_name(v) {
                    errors.push(ValidationError::new(
                        label,
                        "must be a plain application name, never a command line, flags or a path",
                    ));
                }
            }
        }
        if let Some(v) = &self.apps.font_family {
            if !crate::validate::is_safe_font_family(v) {
                errors.push(ValidationError::new(
                    "apps.fontFamily",
                    "must be a bounded font family name without control or CSS metacharacters",
                ));
            }
        }

        if let Some(canvas) = &self.canvas {
            errors.extend(canvas.validate_at("canvas"));
        }
        if let Some(material) = &self.material {
            errors.extend(material.validate_at("material"));
        }
        if let Some(morph) = &self.morph {
            errors.extend(morph.validate_at("morph"));
        }
        if let Some(kiosk) = &self.kiosk {
            errors.extend(kiosk.validate_at("kiosk"));
        }
        if let Some(spatial) = &self.spatial {
            errors.extend(spatial.validate_at("spatial"));
        }
        if let Some(companion) = &self.companion {
            errors.extend(companion.validate_at("companion"));
        }

        if let Ok(raw) = serde_json::to_value(self) {
            scan_secrets(&raw, "rice", &mut errors);
            scan_forbidden(&raw, "rice", &mut errors);
        }
        errors
    }
}

/// Canonical deterministic serialization (stable field order,
/// two-space indent, trailing newline).
pub fn canonical_rice_json(rice: &RiceProject) -> String {
    let mut text = serde_json::to_string_pretty(rice).expect("rice serializes");
    text.push('\n');
    text
}

fn flatten(value: &serde_json::Value, path: &str, out: &mut Vec<(String, String)>) {
    match value {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                flatten(v, &format!("{path}.{k}"), out);
            }
        }
        serde_json::Value::Array(items) => {
            // Layout arrays diff as one value: order is the meaning.
            out.push((path.to_string(), value.to_string()));
            let _ = items;
        }
        other => out.push((
            path.to_string(),
            other.to_string().trim_matches('"').to_string(),
        )),
    }
}

/// Per-field diff between two rice drafts (draft vs applied/base).
pub fn diff_rice(old: &RiceProject, new: &RiceProject) -> Vec<TokenDiff> {
    let mut old_flat = Vec::new();
    let mut new_flat = Vec::new();
    flatten(
        &serde_json::to_value(old).expect("rice serializes"),
        "rice",
        &mut old_flat,
    );
    flatten(
        &serde_json::to_value(new).expect("rice serializes"),
        "rice",
        &mut new_flat,
    );
    let mut diff = Vec::new();
    for (path, new_value) in &new_flat {
        match old_flat.iter().find(|(p, _)| p == path) {
            None => diff.push(TokenDiff {
                path: path.clone(),
                change: "added".into(),
                old_value: None,
                new_value: Some(new_value.clone()),
            }),
            Some((_, old_value)) if old_value != new_value => diff.push(TokenDiff {
                path: path.clone(),
                change: "changed".into(),
                old_value: Some(old_value.clone()),
                new_value: Some(new_value.clone()),
            }),
            _ => {}
        }
    }
    for (path, old_value) in &old_flat {
        if !new_flat.iter().any(|(p, _)| p == path) {
            diff.push(TokenDiff {
                path: path.clone(),
                change: "removed".into(),
                old_value: Some(old_value.clone()),
                new_value: None,
            });
        }
    }
    diff.sort_by(|a, b| a.path.cmp(&b.path));
    diff
}

fn keybind(id: &str, chord: &str, action: &str) -> RiceKeybind {
    RiceKeybind {
        id: id.into(),
        chord: chord.into(),
        action: action.into(),
        argument: None,
        app: None,
        enabled: true,
        origin: KeybindOrigin::ShellDefault,
    }
}

/// Template keybinds: shell-default origin, so a user's own binds
/// (origin `user`) always win over them in a merge.
pub fn default_keybinds() -> Vec<RiceKeybind> {
    let mut binds = vec![
        keybind("close-window", "Mod+Q", "close-window"),
        keybind("focus-left", "Mod+Left", "focus-column-left"),
        keybind("focus-right", "Mod+Right", "focus-column-right"),
        keybind("focus-down", "Mod+Down", "focus-window-down"),
        keybind("focus-up", "Mod+Up", "focus-window-up"),
        keybind("move-column-left", "Mod+Ctrl+Left", "move-column-left"),
        keybind("move-column-right", "Mod+Ctrl+Right", "move-column-right"),
        keybind("workspace-down", "Mod+Page_Down", "focus-workspace-down"),
        keybind("workspace-up", "Mod+Page_Up", "focus-workspace-up"),
        keybind("toggle-overview", "Mod+O", "toggle-overview"),
        keybind("maximize-column", "Mod+F", "maximize-column"),
        keybind("fullscreen", "Mod+Shift+F", "fullscreen-window"),
        keybind("toggle-floating", "Mod+V", "toggle-window-floating"),
        keybind("center-column", "Mod+C", "center-column"),
        keybind("preset-width", "Mod+R", "switch-preset-column-width"),
        keybind("screenshot", "Print", "screenshot"),
        keybind("hotkey-overlay", "Mod+Shift+Slash", "show-hotkey-overlay"),
    ];
    let mut terminal = keybind("launch-terminal", "Mod+T", "launch-app");
    terminal.app = Some("alacritty".into());
    binds.push(terminal);
    for n in 1..=5 {
        let mut bind = keybind(
            &format!("workspace-{n}"),
            &format!("Mod+{n}"),
            "focus-workspace",
        );
        bind.argument = Some(n.to_string());
        binds.push(bind);
    }
    binds
}

pub fn default_window_rules() -> Vec<RiceWindowRule> {
    vec![RiceWindowRule {
        id: "picture-in-picture".into(),
        label: "Picture-in-Picture floats".into(),
        match_app_id: Some("firefox$".into()),
        match_title: Some("^Picture-in-Picture$".into()),
        open_floating: Some(true),
        open_on_workspace: None,
        open_maximized: None,
        open_fullscreen: None,
        opacity: None,
        corner_radius: None,
        clip_to_geometry: None,
        enabled: true,
    }]
}

/// Replace the shell and theme layers (a shell/theme change) while
/// proving the compositor layer — user keybinds and window rules
/// included — is untouched. This is the L3 guarantee applied to a
/// rice: appearance changes cannot reach into compositor settings.
pub fn replace_shell_and_theme(
    rice: &RiceProject,
    shell: ShellLayer,
    theme: ThemeLayer,
) -> (RiceProject, bool) {
    let compositor_before = rice.compositor.clone();
    let mut next = rice.clone();
    next.shell = shell;
    next.theme = theme;
    let preserved = next.compositor == compositor_before;
    (next, preserved)
}

fn bar_item(id: &str, kind: &str, label: &str) -> BarItem {
    BarItem {
        id: id.into(),
        kind: kind.into(),
        label: label.into(),
        enabled: true,
        settings: BTreeMap::new(),
    }
}

fn rice_widget(
    id: &str,
    kind: &str,
    label: &str,
    anchor: WidgetAnchor,
    cx: f64,
    cy: f64,
) -> RiceWidget {
    RiceWidget {
        id: id.into(),
        kind: kind.into(),
        label: label.into(),
        anchor,
        cx,
        cy,
        box_width: 0.0,
        box_height: 0.0,
        rotation_degrees: 0.0,
        enabled: true,
        settings: BTreeMap::new(),
    }
}

fn launch_bind(id: &str, chord: &str, app: &str) -> RiceKeybind {
    let mut bind = keybind(id, chord, "launch-app");
    bind.app = Some(app.into());
    bind
}

fn workspace_rule(id: &str, label: &str, app_id: &str, workspace: &str) -> RiceWindowRule {
    RiceWindowRule {
        id: id.into(),
        label: label.into(),
        match_app_id: Some(app_id.into()),
        match_title: None,
        open_floating: None,
        open_on_workspace: Some(workspace.into()),
        open_maximized: None,
        open_fullscreen: None,
        opacity: None,
        corner_radius: None,
        clip_to_geometry: None,
        enabled: true,
    }
}

/// The three ready-made environments designed for Morena's work:
/// development on niri/Noctalia, gaming on Hyprland, and a calm
/// readable family/focus desktop. They are complete rice data
/// (shell, compositor, theme intent, bar, widgets, keybinds and
/// window rules), never executable configuration.
pub const FEATURED_TEMPLATE_IDS: &[&str] =
    &["scarlix-dev", "scarlix-gaming", "scarlix-family-focus"];

pub fn is_featured_template(template_id: &str) -> bool {
    FEATURED_TEMPLATE_IDS.contains(&template_id)
}

/// Built-in rice templates (Milestone N). Layouts are original
/// Studio compositions; the theme comes from the caller's tokens so
/// a template never carries someone else's palette or assets.
pub fn rice_templates() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        (
            "scarlix-dev",
            "ScarLiX Dev",
            "niri + Noctalia development desktop: violet dark theme, live CPU/RAM, terminal and editor workspaces.",
        ),
        (
            "scarlix-gaming",
            "ScarLiX Gaming",
            "Hyprland gaming session: minimal bottom bar, no blur or animations, gaming intent and Steam workspace.",
        ),
        (
            "scarlix-family-focus",
            "ScarLiX Family / Focus",
            "Calm readable niri desktop for family and focused work: large bar, calendar, welcome card and gentle motion.",
        ),
        (
            "cozy-top",
            "Cozy Top",
            "Floating top bar, clock center, desktop clock and calendar cards.",
        ),
        (
            "minimal-strip",
            "Minimal Strip",
            "Slim full-width strip, few widgets, no desktop widgets.",
        ),
        (
            "bottom-dock",
            "Bottom Dock",
            "Bottom pill bar with centered workspaces and media.",
        ),
    ]
}

pub fn rice_from_template(
    template_id: &str,
    name: &str,
    tokens: ThemeTokens,
) -> Result<RiceProject, ProjectError> {
    let name = if name.trim().is_empty() {
        "My Rice"
    } else {
        name.trim()
    };
    let (bar, desktop_widgets) = match template_id {
        "scarlix-dev" => (
            BarLayout {
                enabled: true,
                position: BarPosition::Top,
                form: BarForm::Floating,
                thickness: 40.0,
                margin_ends: 72.0,
                margin_edge: 10.0,
                padding: 14.0,
                widget_spacing: 6.0,
                radius: 16.0,
                background_opacity: 0.94,
                capsule: true,
                start: vec![
                    bar_item("launcher", "launcher", "Launcher"),
                    bar_item("workspaces", "workspaces", "Workspaces"),
                    bar_item("active-window", "active_window", "Active Window"),
                ],
                center: vec![bar_item("clock", "clock", "Clock")],
                end: vec![
                    bar_item("cpu", "cpu", "CPU"),
                    bar_item("ram", "ram", "RAM"),
                    bar_item("network", "network", "Network"),
                    bar_item("volume", "volume", "Volume"),
                    bar_item("notifications", "notifications", "Notifications"),
                    bar_item("control-center", "control-center", "Control Center"),
                    bar_item("session", "session", "Session"),
                ],
            },
            vec![
                rice_widget(
                    "dev-sysmon",
                    "sysmon",
                    "System Monitor",
                    WidgetAnchor::TopRight,
                    1360.0,
                    170.0,
                ),
                rice_widget(
                    "dev-clock",
                    "clock",
                    "Clock",
                    WidgetAnchor::TopRight,
                    1360.0,
                    380.0,
                ),
            ],
        ),
        "scarlix-gaming" => (
            BarLayout {
                enabled: true,
                position: BarPosition::Bottom,
                form: BarForm::Pills,
                thickness: 42.0,
                margin_ends: 420.0,
                margin_edge: 10.0,
                padding: 14.0,
                widget_spacing: 8.0,
                radius: 21.0,
                background_opacity: 0.92,
                capsule: true,
                start: vec![bar_item("launcher", "launcher", "Launcher")],
                center: vec![bar_item("workspaces", "workspaces", "Workspaces")],
                end: vec![
                    bar_item("volume", "volume", "Volume"),
                    bar_item("network", "network", "Network"),
                    bar_item("clock", "clock", "Clock"),
                    bar_item("session", "session", "Session"),
                ],
            },
            vec![],
        ),
        "scarlix-family-focus" => (
            BarLayout {
                enabled: true,
                position: BarPosition::Top,
                form: BarForm::Framed,
                thickness: 48.0,
                margin_ends: 48.0,
                margin_edge: 12.0,
                padding: 18.0,
                widget_spacing: 10.0,
                radius: 18.0,
                background_opacity: 0.96,
                capsule: true,
                start: vec![
                    bar_item("launcher", "launcher", "Launcher"),
                    bar_item("workspaces", "workspaces", "Workspaces"),
                ],
                center: vec![bar_item("clock", "clock", "Clock")],
                end: vec![
                    bar_item("weather", "weather", "Weather"),
                    bar_item("volume", "volume", "Volume"),
                    bar_item("network", "network", "Network"),
                    bar_item("battery", "battery", "Battery"),
                    bar_item("control-center", "control-center", "Control Center"),
                    bar_item("session", "session", "Session"),
                ],
            },
            vec![
                rice_widget(
                    "family-welcome",
                    "welcome",
                    "Welcome",
                    WidgetAnchor::TopLeft,
                    300.0,
                    190.0,
                ),
                rice_widget(
                    "family-calendar",
                    "calendar",
                    "Calendar",
                    WidgetAnchor::TopRight,
                    1340.0,
                    210.0,
                ),
                rice_widget(
                    "family-clock",
                    "clock",
                    "Clock",
                    WidgetAnchor::TopRight,
                    1340.0,
                    430.0,
                ),
            ],
        ),
        "cozy-top" => (
            BarLayout {
                enabled: true,
                position: BarPosition::Top,
                form: BarForm::Floating,
                thickness: 38.0,
                margin_ends: 100.0,
                margin_edge: 10.0,
                padding: 14.0,
                widget_spacing: 6.0,
                radius: 16.0,
                background_opacity: 0.92,
                capsule: true,
                start: vec![
                    bar_item("launcher", "launcher", "Launcher"),
                    bar_item("workspaces", "workspaces", "Workspaces"),
                ],
                center: vec![bar_item("clock", "clock", "Clock")],
                end: vec![
                    bar_item("media", "media", "Media"),
                    bar_item("tray", "tray", "Tray"),
                    bar_item("notifications", "notifications", "Notifications"),
                    bar_item("network", "network", "Network"),
                    bar_item("volume", "volume", "Volume"),
                    bar_item("battery", "battery", "Battery"),
                    bar_item("control-center", "control-center", "Control Center"),
                    bar_item("session", "session", "Session"),
                ],
            },
            vec![
                RiceWidget {
                    id: "clock-main".into(),
                    kind: "clock".into(),
                    label: "Clock".into(),
                    anchor: WidgetAnchor::TopRight,
                    cx: 1380.0,
                    cy: 150.0,
                    box_width: 0.0,
                    box_height: 0.0,
                    rotation_degrees: 0.0,
                    enabled: true,
                    settings: BTreeMap::from([(
                        "format".to_string(),
                        serde_json::json!("{:%H:%M}"),
                    )]),
                },
                RiceWidget {
                    id: "calendar-main".into(),
                    kind: "calendar".into(),
                    label: "Calendar".into(),
                    anchor: WidgetAnchor::TopRight,
                    cx: 1380.0,
                    cy: 360.0,
                    box_width: 0.0,
                    box_height: 0.0,
                    rotation_degrees: 0.0,
                    enabled: true,
                    settings: BTreeMap::new(),
                },
            ],
        ),
        "minimal-strip" => (
            BarLayout {
                enabled: true,
                position: BarPosition::Top,
                form: BarForm::Strip,
                thickness: 30.0,
                margin_ends: 0.0,
                margin_edge: 0.0,
                padding: 10.0,
                widget_spacing: 8.0,
                radius: 0.0,
                background_opacity: 1.0,
                capsule: false,
                start: vec![bar_item("workspaces", "workspaces", "Workspaces")],
                center: vec![],
                end: vec![
                    bar_item("clock", "clock", "Clock"),
                    bar_item("volume", "volume", "Volume"),
                    bar_item("session", "session", "Session"),
                ],
            },
            vec![],
        ),
        "bottom-dock" => (
            BarLayout {
                enabled: true,
                position: BarPosition::Bottom,
                form: BarForm::Pills,
                thickness: 46.0,
                margin_ends: 320.0,
                margin_edge: 12.0,
                padding: 16.0,
                widget_spacing: 8.0,
                radius: 23.0,
                background_opacity: 0.9,
                capsule: true,
                start: vec![bar_item("launcher", "launcher", "Launcher")],
                center: vec![
                    bar_item("workspaces", "workspaces", "Workspaces"),
                    bar_item("media", "media", "Media"),
                ],
                end: vec![
                    bar_item("clock", "clock", "Clock"),
                    bar_item("control-center", "control-center", "Control Center"),
                ],
            },
            vec![RiceWidget {
                id: "welcome-main".into(),
                kind: "welcome".into(),
                label: "Welcome".into(),
                anchor: WidgetAnchor::Center,
                cx: 800.0,
                cy: 420.0,
                box_width: 0.0,
                box_height: 0.0,
                rotation_degrees: 0.0,
                enabled: true,
                settings: BTreeMap::new(),
            }],
        ),
        other => {
            return Err(ProjectError::new(
                "RICE_TEMPLATE_UNKNOWN",
                format!("unknown rice template {other:?}"),
            ))
        }
    };
    let mut rice = RiceProject {
        schema_version: RICE_SCHEMA_VERSION.into(),
        name: name.to_string(),
        plate_width: 1600.0,
        plate_height: 900.0,
        shell: ShellLayer {
            target: "noctalia".into(),
            bar,
            desktop_widgets,
            lock_widgets: vec![RiceWidget {
                id: "lock-clock".into(),
                kind: "clock".into(),
                label: "Lock clock".into(),
                anchor: WidgetAnchor::Center,
                cx: 800.0,
                cy: 360.0,
                box_width: 0.0,
                box_height: 0.0,
                rotation_degrees: 0.0,
                enabled: true,
                settings: BTreeMap::from([("format".to_string(), serde_json::json!("{:%H:%M}"))]),
            }],
        },
        compositor: CompositorLayer {
            target: "niri".into(),
            gaps: 12.0,
            border_width: 2.0,
            corner_radius: 14.0,
            blur: true,
            focus_ring_width: 4.0,
            center_focused_column: CenterFocusedColumn::Never,
            default_column_proportion: Some(0.5),
            layout: default_layout(),
            animations: true,
            autostart_apps: Vec::new(),
            gaming: false,
            keybinds: default_keybinds(),
            window_rules: default_window_rules(),
        },
        theme: ThemeLayer {
            tokens,
            variant: "both".into(),
            palette_name: name.to_string(),
        },
        apps: AppsLayer {
            terminal: Some("alacritty".into()),
            launcher: None,
            font_family: None,
        },
        canvas: None,
        material: None,
        morph: None,
        kiosk: None,
        spatial: None,
        companion: None,
    };

    // Featured environments carry their complete compositor, app,
    // keybind and window-rule intent, not just a bar layout.
    match template_id {
        "scarlix-dev" => {
            rice.compositor.gaps = 10.0;
            rice.compositor.corner_radius = 14.0;
            rice.compositor.center_focused_column = CenterFocusedColumn::OnOverflow;
            rice.compositor.default_column_proportion = Some(0.55);
            rice.compositor.layout = "scrolling".into();
            rice.compositor
                .keybinds
                .push(launch_bind("launch-editor", "Mod+E", "code"));
            rice.compositor
                .keybinds
                .push(launch_bind("launch-browser", "Mod+B", "firefox"));
            rice.compositor.window_rules.push(workspace_rule(
                "editor-workspace",
                "Editor opens on dev workspace",
                "code$",
                "dev",
            ));
            rice.compositor.window_rules.push(workspace_rule(
                "browser-workspace",
                "Browser opens on web workspace",
                "firefox$",
                "web",
            ));
            rice.theme.variant = "dark".into();
            rice.theme.palette_name = "Violet Night".into();
            rice.apps.font_family = Some("JetBrains Mono".into());
        }
        "scarlix-gaming" => {
            rice.compositor.target = "hyprland".into();
            rice.compositor.gaps = 6.0;
            rice.compositor.border_width = 1.0;
            rice.compositor.corner_radius = 10.0;
            rice.compositor.blur = false;
            rice.compositor.focus_ring_width = 2.0;
            rice.compositor.default_column_proportion = Some(1.0);
            rice.compositor.layout = "dwindle".into();
            rice.compositor.animations = false;
            rice.compositor.autostart_apps = vec!["steam".into()];
            rice.compositor.gaming = true;
            rice.compositor
                .keybinds
                .push(launch_bind("launch-steam", "Mod+G", "steam"));
            rice.compositor.window_rules.push(workspace_rule(
                "steam-workspace",
                "Steam opens on game workspace",
                "steam$",
                "game",
            ));
            rice.theme.variant = "dark".into();
            rice.theme.palette_name = "Ember Dusk".into();
            rice.apps.font_family = Some("Inter".into());
        }
        "scarlix-family-focus" => {
            rice.compositor.gaps = 16.0;
            rice.compositor.border_width = 2.0;
            rice.compositor.corner_radius = 18.0;
            rice.compositor.focus_ring_width = 5.0;
            rice.compositor.center_focused_column = CenterFocusedColumn::Always;
            rice.compositor.default_column_proportion = Some(0.65);
            rice.compositor.layout = "scrolling".into();
            rice.compositor
                .keybinds
                .push(launch_bind("launch-browser", "Mod+B", "firefox"));
            let mut browser = workspace_rule(
                "browser-family",
                "Browser opens maximized for family",
                "firefox$",
                "family",
            );
            browser.open_maximized = Some(true);
            rice.compositor.window_rules.push(browser);
            rice.theme.variant = "dark".into();
            rice.theme.palette_name = "Forest Mist".into();
            rice.apps.font_family = Some("Inter".into());
        }
        _ => {}
    }
    let issues = rice.validate();
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    Ok(rice)
}

/// Plan a universal rice export (rice model + theme tokens +
/// manifest) into a user-chosen directory. Planning never writes;
/// apply goes through the transactional apply (Milestone G).
pub fn plan_rice_export(
    manifest: &ProjectManifest,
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
    let mut warnings = Vec::new();
    let rice_content = canonical_rice_json(rice);
    let tokens_content = canonical_tokens_json(&rice.theme.tokens);
    let manifest_content = adapter_export_manifest_json(
        manifest,
        "scarlix.universal",
        crate::VERSION,
        &[
            (RICE_PATH, &content_hash(&rice_content)),
            ("theme/tokens.json", &content_hash(&tokens_content)),
        ],
    );
    let files = vec![
        plan_file(dest_dir, RICE_PATH, rice_content, None, &mut warnings)?,
        plan_file(
            dest_dir,
            "theme/tokens.json",
            tokens_content,
            Some(&rice.theme.tokens),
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
        adapter_id: "scarlix.universal".into(),
        adapter_version: crate::VERSION.to_string(),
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

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap()
    }

    #[test]
    fn audit_v12_terminal_flags_and_newline_labels_refused() {
        let mut rice = rice_from_template("cozy-top", "Test", tokens()).unwrap();
        rice.apps.terminal = Some("kitty --flag".into());
        assert!(rice.validate().iter().any(|e| e.path == "apps.terminal"));
        rice.apps.terminal = Some("kitty".into());
        rice.name = "bad\nname".into();
        assert!(rice.validate().iter().any(|e| e.path == "name"));
        rice.name = "Good".into();
        rice.apps.font_family = Some("Font; } body {".into());
        assert!(rice.validate().iter().any(|e| e.path == "apps.fontFamily"));
    }

    #[test]
    fn templates_are_valid_and_distinct() {
        for (id, _, _) in rice_templates() {
            let rice = rice_from_template(id, "Test Rice", tokens()).unwrap();
            assert_eq!(rice.validate(), vec![], "template {id}");
            assert_eq!(rice.shell.target, "noctalia");
            assert_eq!(
                rice.compositor.target,
                if id == "scarlix-gaming" {
                    "hyprland"
                } else {
                    "niri"
                }
            );
        }
        assert!(rice_from_template("nope", "X", tokens()).is_err());
        let dev = rice_from_template("scarlix-dev", "ScarLiX Dev", tokens()).unwrap();
        assert!(dev.shell.bar.end.iter().any(|i| i.kind == "cpu"));
        assert!(dev
            .compositor
            .keybinds
            .iter()
            .any(|b| b.app.as_deref() == Some("code")));
        let gaming = rice_from_template("scarlix-gaming", "ScarLiX Gaming", tokens()).unwrap();
        assert!(
            gaming.compositor.gaming && !gaming.compositor.blur && !gaming.compositor.animations
        );
        assert_eq!(gaming.shell.bar.position, BarPosition::Bottom);
        let family = rice_from_template("scarlix-family-focus", "Family", tokens()).unwrap();
        assert_eq!(family.shell.bar.thickness, 48.0);
        assert_eq!(family.shell.desktop_widgets.len(), 3);
        assert_eq!(FEATURED_TEMPLATE_IDS.len(), 3);
    }

    #[test]
    fn duplicate_ids_and_commands_rejected() {
        let mut rice = rice_from_template("cozy-top", "X", tokens()).unwrap();
        rice.shell
            .bar
            .end
            .push(bar_item("clock", "clock", "Clock 2"));
        rice.shell.desktop_widgets[0]
            .settings
            .insert("exec".into(), serde_json::json!("rm -rf /"));
        let errors = rice.validate();
        assert!(errors.iter().any(|e| e.message.contains("duplicate")));
        assert!(errors.iter().any(|e| e.message.contains("settings only")));
    }

    #[test]
    fn out_of_plate_and_bad_variant_rejected() {
        let mut rice = rice_from_template("minimal-strip", "X", tokens()).unwrap();
        rice.shell.lock_widgets[0].cx = 99999.0;
        rice.theme.variant = "sepia".into();
        rice.apps.terminal = Some("alacritty; rm -rf /".into());
        let errors = rice.validate();
        assert!(errors.iter().any(|e| e.path.ends_with(".cx")));
        assert!(errors.iter().any(|e| e.path == "theme.variant"));
        assert!(errors.iter().any(|e| e.path == "apps.terminal"));
    }

    #[test]
    fn canonical_json_is_deterministic_and_diff_works() {
        let rice = rice_from_template("cozy-top", "X", tokens()).unwrap();
        assert_eq!(canonical_rice_json(&rice), canonical_rice_json(&rice));
        let round = RiceProject::from_json(&canonical_rice_json(&rice)).unwrap();
        assert_eq!(round, rice);
        let mut changed = rice.clone();
        changed.shell.bar.thickness = 44.0;
        changed.shell.bar.center.clear();
        let diff = diff_rice(&rice, &changed);
        assert!(diff.iter().any(|d| d.path == "rice.shell.bar.thickness"));
        assert!(diff.iter().any(|d| d.path == "rice.shell.bar.center"));
    }

    #[test]
    fn sample_rice_on_disk_is_valid() {
        let text = include_str!("../../../examples/rices/midnight-cozy/rice/rice.json");
        let rice = RiceProject::from_json(text).unwrap();
        assert_eq!(rice.validate(), vec![]);
        let manifest = ProjectManifest::from_json(include_str!(
            "../../../examples/rices/midnight-cozy/project.sudp.json"
        ))
        .unwrap();
        assert_eq!(manifest.validate(), vec![]);
    }

    #[test]
    fn chord_normalization_and_conflicts() {
        assert_eq!(
            normalize_chord("Shift+Mod+q").as_deref(),
            Some("Mod+Shift+q")
        );
        assert_eq!(
            normalize_chord("ctrl+alt+Delete").as_deref(),
            Some("Ctrl+Alt+Delete")
        );
        assert_eq!(normalize_chord("Mod+Mod+Q"), None);
        assert_eq!(normalize_chord("Mod+"), None);
        assert_eq!(normalize_chord("Mod+Shift"), None);
        assert_eq!(normalize_chord("Mod+Q;rm"), None);
        assert_eq!(normalize_chord("Hyper+Q"), None);
        let mut rice = rice_from_template("cozy-top", "X", tokens()).unwrap();
        let mut dupe = rice.compositor.keybinds[0].clone();
        dupe.id = "close-again".into();
        dupe.chord = "mod+Q".into();
        rice.compositor.keybinds.push(dupe);
        let conflicts = keybind_conflicts(&rice.compositor.keybinds);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].chord, "Mod+Q");
        assert!(rice
            .validate()
            .iter()
            .any(|e| e.message.contains("keybind conflict")));
        // A disabled duplicate is not a conflict.
        rice.compositor.keybinds.last_mut().unwrap().enabled = false;
        assert!(keybind_conflicts(&rice.compositor.keybinds).is_empty());
        assert_eq!(rice.validate(), vec![]);
    }

    #[test]
    fn keybind_actions_and_launch_app_are_bounded() {
        let mut rice = rice_from_template("cozy-top", "X", tokens()).unwrap();
        rice.compositor.keybinds[0].action = "spawn-sh".into();
        assert!(rice
            .validate()
            .iter()
            .any(|e| e.message.contains("unknown universal action")));
        let mut rice = rice_from_template("cozy-top", "X", tokens()).unwrap();
        let term = rice
            .compositor
            .keybinds
            .iter_mut()
            .find(|b| b.action == "launch-app")
            .unwrap();
        term.app = Some("alacritty; rm -rf /".into());
        assert!(rice.validate().iter().any(|e| e.path.ends_with(".app")));
        let mut rice = rice_from_template("cozy-top", "X", tokens()).unwrap();
        rice.compositor.keybinds[0].argument = Some("1".into());
        assert!(rice
            .validate()
            .iter()
            .any(|e| e.message.contains("takes no argument")));
    }

    #[test]
    fn window_rules_validated() {
        let mut rice = rice_from_template("cozy-top", "X", tokens()).unwrap();
        assert_eq!(rice.validate(), vec![]);
        rice.compositor.window_rules[0].opacity = Some(1.5);
        rice.compositor.window_rules[0].open_on_workspace = Some("/etc/passwd".into());
        let errors = rice.validate();
        assert!(errors.iter().any(|e| e.path.ends_with(".opacity")));
        assert!(errors.iter().any(|e| e.path.ends_with(".openOnWorkspace")));
        let mut rice = rice_from_template("cozy-top", "X", tokens()).unwrap();
        rice.compositor.window_rules[0].open_floating = None;
        assert!(rice
            .validate()
            .iter()
            .any(|e| e.message.contains("at least one property")));
    }

    #[test]
    fn user_keybinds_survive_theme_shell_change_and_merge() {
        let mut rice = rice_from_template("cozy-top", "X", tokens()).unwrap();
        rice.compositor.keybinds[0].origin = KeybindOrigin::User;
        rice.compositor.keybinds[0].action = "toggle-overview".into();
        let (next, preserved) = replace_shell_and_theme(
            &rice,
            rice.shell.clone(),
            ThemeLayer {
                tokens: tokens(),
                variant: "dark".into(),
                palette_name: "Other".into(),
            },
        );
        assert!(preserved);
        assert_eq!(next.compositor, rice.compositor);

        let user = vec![rice.compositor.keybinds[0].clone()];
        let incoming = default_keybinds();
        let (effective, shadowed) = merge_rice_keybinds(&user, &incoming);
        assert_eq!(effective[0].action, "toggle-overview");
        assert!(shadowed.contains(&"close-window".to_string()));
        assert_eq!(effective.iter().filter(|b| b.chord == "Mod+Q").count(), 1);
    }

    #[test]
    fn old_rice_json_without_compositor_fields_still_parses() {
        // The shipped sample predates Milestone P fields.
        let text = include_str!("../../../examples/rices/midnight-cozy/rice/rice.json");
        let rice = RiceProject::from_json(text).unwrap();
        assert!(rice.compositor.keybinds.is_empty());
        assert_eq!(rice.compositor.focus_ring_width, 4.0);
        assert_eq!(rice.validate(), vec![]);
    }

    #[test]
    fn anchor_fractions() {
        assert_eq!(WidgetAnchor::TopLeft.fraction(), (0.0, 0.0));
        assert_eq!(WidgetAnchor::Center.fraction(), (0.5, 0.5));
        assert_eq!(WidgetAnchor::BottomRight.fraction(), (1.0, 1.0));
    }
}
