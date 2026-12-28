//! Kiosk / companion deck editor model (Milestone Z1): pages of
//! tiles for an external device (old phone, tablet, browser panel)
//! attached to the PC, exported to a Dekko/PhoneBox config.
//!
//! Security model, by construction:
//! - The portable layer that lives in a rice carries **registered
//!   action ids only** — no commands, URLs, paths or key strings.
//!   A shared rice therefore cannot smuggle executable content; the
//!   rice validator's forbidden-key/URL scan also rejects them.
//! - The payload behind an action (app name, URL, path, keys, user
//!   command) is a [`LocalActionBinding`] that exists only locally
//!   and reaches an export only when its action id is explicitly
//!   confirmed by the user, with the literal payload previewed.
//! - Studio opens no server and no LAN listener. Pairing, TLS and
//!   revocation belong to PhoneBox; the export is a deterministic
//!   file plus a privacy manifest and a diff-friendly report.
//! - Destructive actions must declare a confirmation gesture, and
//!   sensitive pages are opt-in and never shown on a locked PC.
//!
//! Dekko config shape verified 2026-12-28 from `config.example.json`
//! and `docs/CONFIGURATION.md` on main `34da5f6` (MIT, format only):
//! `shortcuts.grid` (max 12) / `dock` (max 6) / `more` (max 4 tile
//! pages), items `name` + one of `app|url|run|path|shortcut|keys`,
//! `glyph`, `colours`, theme object, `standby.*`, `tablet.beside`.
//! Dekko pins PhoneBox 0.13; niri is untested upstream, so live
//! behaviour is a runbook gate, never claimed here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::material::MaterialLayer;
use crate::theme::ThemeTokens;
use crate::validate::{is_hex_color, is_safe_text, ValidationError};

pub const MAX_DEVICES: usize = 8;
pub const MAX_PAGES: usize = 16;
pub const MAX_ACTIONS: usize = 128;
pub const MAX_PUSH_VALUES: usize = 64;
/// Dekko limits from the verified format.
pub const DEKKO_GRID_MAX: usize = 12;
pub const DEKKO_DOCK_MAX: usize = 6;
pub const DEKKO_MORE_PAGES_MAX: usize = 4;
/// PhoneBox push value limit documented by Dekko.
pub const PUSH_VALUE_MAX_BYTES: u64 = 64 * 1024;
pub const PHONEBOX_PINNED_VERSION: &str = "0.13";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeviceKind {
    PhonePortrait,
    PhoneLandscape,
    TabletSplit,
    BrowserPanel,
}

impl DeviceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            DeviceKind::PhonePortrait => "phone-portrait",
            DeviceKind::PhoneLandscape => "phone-landscape",
            DeviceKind::TabletSplit => "tablet-split",
            DeviceKind::BrowserPanel => "browser-panel",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeArea {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
}

/// One external device as a profile on the canvas plate. Position
/// is editor intent (where the device sits beside the desktop),
/// not a claim about the real device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceProfile {
    pub id: String,
    pub label: String,
    pub kind: DeviceKind,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub safe_area: SafeArea,
    /// Minimum touch target, logical px. Below 40 is rejected:
    /// a kiosk tile a finger cannot hit is a broken kiosk.
    pub touch_target_px: f64,
    #[serde(default)]
    pub oled: bool,
    #[serde(default)]
    pub pixel_shift: bool,
    /// Dim the panel after this many idle minutes; 0 = never.
    #[serde(default)]
    pub dim_after_minutes: u32,
    /// Canvas plate position of the device preview.
    #[serde(default)]
    pub canvas_x: f64,
    #[serde(default)]
    pub canvas_y: f64,
    /// Tablet split: template shown beside the shortcuts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PageTemplate {
    Shortcuts,
    Controls,
    Standby,
    Music,
    Tasks,
    Agents,
    Custom,
}

impl PageTemplate {
    pub fn as_str(&self) -> &'static str {
        match self {
            PageTemplate::Shortcuts => "shortcuts",
            PageTemplate::Controls => "controls",
            PageTemplate::Standby => "standby",
            PageTemplate::Music => "music",
            PageTemplate::Tasks => "tasks",
            PageTemplate::Agents => "agents",
            PageTemplate::Custom => "custom",
        }
    }
    /// Tile pages export into Dekko shortcuts/more; the rest are
    /// Dekko's own pages toggled by config sections.
    pub fn is_tile_page(&self) -> bool {
        matches!(self, PageTemplate::Shortcuts | PageTemplate::Custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConfirmGesture {
    None,
    TapAgain,
    Hold,
}

impl ConfirmGesture {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConfirmGesture::None => "none",
            ConfirmGesture::TapAgain => "tap-again",
            ConfirmGesture::Hold => "hold",
        }
    }
}

/// One tile: a label and registered action ids for tap/hold.
/// Never a payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KioskTile {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph: Option<String>,
    /// Two hex colours, top and bottom (Dekko `colours`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colours: Option<[String; 2]>,
    pub tap_action_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_action_id: Option<String>,
    #[serde(default = "default_confirm")]
    pub confirm: ConfirmGesture,
}

fn default_confirm() -> ConfirmGesture {
    ConfirmGesture::None
}

/// A page is a kiosk mode: one job per screen, spatial neighbours,
/// and privacy flags the export and manifest honour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckPage {
    pub id: String,
    pub name: String,
    pub template: PageTemplate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(default)]
    pub tiles: Vec<KioskTile>,
    #[serde(default)]
    pub dock_tiles: Vec<KioskTile>,
    /// Spatial navigation neighbours by page id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<String>,
    /// Shows personal content (tasks, meetings, agent sessions).
    #[serde(default)]
    pub sensitive: bool,
    /// Sensitive pages must be explicitly opted in.
    #[serde(default)]
    pub opt_in: bool,
    /// May be shown while the PC is locked. Forbidden for
    /// sensitive pages.
    #[serde(default)]
    pub show_on_lock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionKind {
    OpenApp,
    OpenUrl,
    OpenPath,
    Keys,
    Media,
    System,
    UserCommand,
}

impl ActionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ActionKind::OpenApp => "open-app",
            ActionKind::OpenUrl => "open-url",
            ActionKind::OpenPath => "open-path",
            ActionKind::Keys => "keys",
            ActionKind::Media => "media",
            ActionKind::System => "system",
            ActionKind::UserCommand => "user-command",
        }
    }
    /// Dekko item key the local payload exports as, when the kind
    /// has one. Media/system are Dekko Controls, not shortcut
    /// items, so they never export a payload.
    pub fn dekko_key(&self) -> Option<&'static str> {
        match self {
            ActionKind::OpenApp => Some("app"),
            ActionKind::OpenUrl => Some("url"),
            ActionKind::OpenPath => Some("path"),
            ActionKind::Keys => Some("keys"),
            ActionKind::UserCommand => Some("run"),
            ActionKind::Media | ActionKind::System => None,
        }
    }
}

/// A registered action: id, label and kind only. The payload is a
/// local binding, never part of the portable layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredAction {
    pub id: String,
    pub label: String,
    pub kind: ActionKind,
    /// Kill / lock / sleep / record class. Requires a
    /// confirmation gesture on every tile that triggers it.
    #[serde(default)]
    pub destructive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PushValueType {
    Text,
    Number,
    Boolean,
    Percent,
}

/// A typed value pushed PC -> device, declared by a widget SDK
/// contract. The device receives the rendered value only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushValue {
    pub id: String,
    pub label: String,
    pub value_type: PushValueType,
    /// Widget SDK catalog/contract id producing the value.
    pub source_widget_id: String,
    pub max_bytes: u64,
    pub stale_after_seconds: u32,
    #[serde(default)]
    pub sensitive: bool,
}

/// Time-based mode rules (lock -> standby -> dark, music, agent).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KioskTimeRules {
    #[serde(default = "default_true")]
    pub standby_on_lock: bool,
    /// Idle minutes until standby; 0 = off.
    #[serde(default = "default_idle")]
    pub standby_after_idle_minutes: u32,
    /// Minutes until the dark night clock; 0 = off.
    #[serde(default = "default_dark")]
    pub dark_after_minutes: u32,
    #[serde(default = "default_true")]
    pub music_page_on_play: bool,
    #[serde(default = "default_true")]
    pub agent_waiting_pill: bool,
}

fn default_true() -> bool {
    true
}
fn default_idle() -> u32 {
    10
}
fn default_dark() -> u32 {
    30
}

impl Default for KioskTimeRules {
    fn default() -> Self {
        KioskTimeRules {
            standby_on_lock: true,
            standby_after_idle_minutes: 10,
            dark_after_minutes: 30,
            music_page_on_play: true,
            agent_waiting_pill: true,
        }
    }
}

/// Optional Dekko parts. All off by default; enabling one is an
/// explicit opt-in the privacy manifest reports.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KioskParts {
    #[serde(default)]
    pub tasks: bool,
    #[serde(default)]
    pub meetings: bool,
    #[serde(default)]
    pub recorder: bool,
    /// Lyrics leave the home network (LRCLIB) while open.
    #[serde(default)]
    pub music_lyrics: bool,
}

/// The kiosk layer of a rice. Optional in the rice JSON; older
/// rices round-trip without one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KioskLayer {
    #[serde(default)]
    pub devices: Vec<DeviceProfile>,
    #[serde(default)]
    pub pages: Vec<DeckPage>,
    #[serde(default)]
    pub actions: Vec<RegisteredAction>,
    #[serde(default)]
    pub push_values: Vec<PushValue>,
    #[serde(default)]
    pub time_rules: KioskTimeRules,
    #[serde(default)]
    pub parts: KioskParts,
    /// BCP-47-ish tag for dates on the device, e.g. `sk-SK`.
    #[serde(default = "default_locale")]
    pub locale: String,
}

fn default_locale() -> String {
    "en-GB".into()
}

/// Local-only payload behind a registered action. Never stored in
/// a rice; reaches an export only after explicit confirmation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalActionBinding {
    pub action_id: String,
    pub payload: String,
}

fn is_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

fn is_locale_tag(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    (parts.len() == 1 || parts.len() == 2)
        && parts[0].len() == 2
        && parts[0].chars().all(|c| c.is_ascii_lowercase())
        && (parts.len() == 1
            || (parts[1].len() == 2 && parts[1].chars().all(|c| c.is_ascii_uppercase())))
}

impl KioskLayer {
    pub fn validate(&self) -> Vec<ValidationError> {
        self.validate_at("kiosk")
    }

    pub(crate) fn validate_at(&self, prefix: &str) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let mut err = |path: String, message: String| {
            errors.push(ValidationError::new(path, message));
        };

        if !is_locale_tag(&self.locale) {
            err(
                format!("{prefix}.locale"),
                "must be a language tag like sk-SK".into(),
            );
        }

        if self.devices.len() > MAX_DEVICES {
            err(
                format!("{prefix}.devices"),
                format!("at most {MAX_DEVICES} device profiles"),
            );
        }
        let mut device_ids: Vec<&str> = Vec::new();
        for (i, device) in self.devices.iter().enumerate() {
            let at = format!("{prefix}.devices[{i}]");
            if !is_slug(&device.id) {
                err(format!("{at}.id"), "must be a slug".into());
            }
            if device_ids.contains(&device.id.as_str()) {
                err(
                    format!("{at}.id"),
                    format!("duplicate device id '{}'", device.id),
                );
            }
            device_ids.push(&device.id);
            if !is_safe_text(&device.label, 128) {
                err(format!("{at}.label"), "must be bounded safe text".into());
            }
            for (name, value, max) in [
                ("width", device.width, 7680.0),
                ("height", device.height, 4320.0),
            ] {
                if !value.is_finite() || !(100.0..=max).contains(&value) {
                    err(
                        format!("{at}.{name}"),
                        format!("must be a number in [100, {max}]"),
                    );
                }
            }
            if !device.touch_target_px.is_finite()
                || !(40.0..=200.0).contains(&device.touch_target_px)
            {
                err(
                    format!("{at}.touchTargetPx"),
                    "must be in [40, 200]; smaller targets cannot be hit reliably".into(),
                );
            }
            for (name, value) in [
                ("top", device.safe_area.top),
                ("bottom", device.safe_area.bottom),
                ("left", device.safe_area.left),
                ("right", device.safe_area.right),
            ] {
                if !value.is_finite() || !(0.0..=500.0).contains(&value) {
                    err(
                        format!("{at}.safeArea.{name}"),
                        "must be a number in [0, 500]".into(),
                    );
                }
            }
            if let Some(beside) = &device.beside {
                if !["auto", "tasks", "music", "agents", "clock", "none"].contains(&beside.as_str())
                {
                    err(
                        format!("{at}.beside"),
                        "must be auto, tasks, music, agents, clock or none".into(),
                    );
                }
            }
        }

        if self.actions.len() > MAX_ACTIONS {
            err(
                format!("{prefix}.actions"),
                format!("at most {MAX_ACTIONS} registered actions"),
            );
        }
        let mut action_by_id: BTreeMap<&str, &RegisteredAction> = BTreeMap::new();
        for (i, action) in self.actions.iter().enumerate() {
            let at = format!("{prefix}.actions[{i}]");
            if !is_slug(&action.id) {
                err(format!("{at}.id"), "must be a slug".into());
            }
            if action_by_id.contains_key(action.id.as_str()) {
                err(
                    format!("{at}.id"),
                    format!("duplicate action id '{}'", action.id),
                );
            }
            action_by_id.insert(&action.id, action);
            if !is_safe_text(&action.label, 128) {
                err(format!("{at}.label"), "must be bounded safe text".into());
            }
        }

        if self.pages.len() > MAX_PAGES {
            err(
                format!("{prefix}.pages"),
                format!("at most {MAX_PAGES} pages"),
            );
        }
        let page_ids: Vec<&str> = self.pages.iter().map(|p| p.id.as_str()).collect();
        let tile_pages = self
            .pages
            .iter()
            .filter(|p| p.template.is_tile_page())
            .count();
        if tile_pages > DEKKO_MORE_PAGES_MAX + 1 {
            err(
                format!("{prefix}.pages"),
                format!(
                    "Dekko exports at most {} tile pages (grid + {} more), got {tile_pages}",
                    DEKKO_MORE_PAGES_MAX + 1,
                    DEKKO_MORE_PAGES_MAX
                ),
            );
        }
        let mut seen_pages: Vec<&str> = Vec::new();
        for (i, page) in self.pages.iter().enumerate() {
            let at = format!("{prefix}.pages[{i}]");
            if !is_slug(&page.id) {
                err(format!("{at}.id"), "must be a slug".into());
            }
            if seen_pages.contains(&page.id.as_str()) {
                err(
                    format!("{at}.id"),
                    format!("duplicate page id '{}'", page.id),
                );
            }
            seen_pages.push(&page.id);
            if !is_safe_text(&page.name, 128) {
                err(format!("{at}.name"), "must be bounded safe text".into());
            }
            if let Some(device_id) = &page.device_id {
                if !device_ids.contains(&device_id.as_str()) {
                    err(
                        format!("{at}.deviceId"),
                        format!("unknown device '{device_id}'"),
                    );
                }
            }
            for (name, neighbour) in [
                ("left", &page.left),
                ("right", &page.right),
                ("up", &page.up),
                ("down", &page.down),
            ] {
                if let Some(neighbour) = neighbour {
                    if !page_ids.contains(&neighbour.as_str()) {
                        err(
                            format!("{at}.{name}"),
                            format!("unknown neighbour page '{neighbour}'"),
                        );
                    }
                    if neighbour == &page.id {
                        err(
                            format!("{at}.{name}"),
                            "a page cannot be its own neighbour".into(),
                        );
                    }
                }
            }
            if page.sensitive && !page.opt_in {
                err(
                    format!("{at}.optIn"),
                    "sensitive pages are opt-in only".into(),
                );
            }
            if page.sensitive && page.show_on_lock {
                err(
                    format!("{at}.showOnLock"),
                    "sensitive content must not show while the PC is locked".into(),
                );
            }
            if page.tiles.len() > DEKKO_GRID_MAX {
                err(
                    format!("{at}.tiles"),
                    format!("Dekko grid holds at most {DEKKO_GRID_MAX} tiles"),
                );
            }
            if page.dock_tiles.len() > DEKKO_DOCK_MAX {
                err(
                    format!("{at}.dockTiles"),
                    format!("Dekko dock holds at most {DEKKO_DOCK_MAX} tiles"),
                );
            }
            for (label, tiles) in [("tiles", &page.tiles), ("dockTiles", &page.dock_tiles)] {
                let mut tile_ids: Vec<&str> = Vec::new();
                for (j, tile) in tiles.iter().enumerate() {
                    let tile_at = format!("{at}.{label}[{j}]");
                    if !is_slug(&tile.id) {
                        err(format!("{tile_at}.id"), "must be a slug".into());
                    }
                    if tile_ids.contains(&tile.id.as_str()) {
                        err(
                            format!("{tile_at}.id"),
                            format!("duplicate tile id '{}'", tile.id),
                        );
                    }
                    tile_ids.push(&tile.id);
                    if !is_safe_text(&tile.label, 64) {
                        err(
                            format!("{tile_at}.label"),
                            "must be bounded safe text".into(),
                        );
                    }
                    if let Some(colours) = &tile.colours {
                        if !colours.iter().all(|c| is_hex_color(c)) {
                            err(
                                format!("{tile_at}.colours"),
                                "must be two hex colours".into(),
                            );
                        }
                    }
                    for (name, action_id) in [
                        ("tapActionId", Some(&tile.tap_action_id)),
                        ("holdActionId", tile.hold_action_id.as_ref()),
                    ] {
                        if let Some(action_id) = action_id {
                            match action_by_id.get(action_id.as_str()) {
                                None => err(
                                    format!("{tile_at}.{name}"),
                                    format!("unknown registered action '{action_id}'"),
                                ),
                                Some(action) => {
                                    if action.destructive && tile.confirm == ConfirmGesture::None {
                                        err(
                                            format!("{tile_at}.confirm"),
                                            format!(
                                                "destructive action '{action_id}' requires a \
                                                 confirmation gesture (tap-again or hold)"
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if self.push_values.len() > MAX_PUSH_VALUES {
            err(
                format!("{prefix}.pushValues"),
                format!("at most {MAX_PUSH_VALUES} push values"),
            );
        }
        let mut push_ids: Vec<&str> = Vec::new();
        for (i, value) in self.push_values.iter().enumerate() {
            let at = format!("{prefix}.pushValues[{i}]");
            if !is_slug(&value.id) {
                err(format!("{at}.id"), "must be a slug".into());
            }
            if push_ids.contains(&value.id.as_str()) {
                err(
                    format!("{at}.id"),
                    format!("duplicate push value id '{}'", value.id),
                );
            }
            push_ids.push(&value.id);
            if !is_safe_text(&value.label, 128) {
                err(format!("{at}.label"), "must be bounded safe text".into());
            }
            if !is_slug(&value.source_widget_id) {
                err(
                    format!("{at}.sourceWidgetId"),
                    "must be a widget SDK id slug".into(),
                );
            }
            if value.max_bytes == 0 || value.max_bytes > PUSH_VALUE_MAX_BYTES {
                err(
                    format!("{at}.maxBytes"),
                    format!("must be in 1..={PUSH_VALUE_MAX_BYTES} (PhoneBox push limit)"),
                );
            }
            if value.stale_after_seconds == 0 || value.stale_after_seconds > 86_400 {
                err(
                    format!("{at}.staleAfterSeconds"),
                    "must be in 1..=86400".into(),
                );
            }
        }
        errors
    }

    /// The shared-rice view: identical to the layer, because the
    /// layer carries no payloads by construction. Kept as an
    /// explicit step so callers state the redaction intent.
    pub fn redacted_for_sharing(&self) -> KioskLayer {
        self.clone()
    }
}

/// Theme colours for the deck, derived from the rice tokens and
/// glass material so the phone wears the desktop's colours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KioskTheme {
    pub background: String,
    pub foreground: String,
    pub accent: String,
    pub red: String,
    pub orange: String,
    pub yellow: String,
    pub green: String,
    pub cyan: String,
    pub purple: String,
    /// Glass intent carried beside the Dekko colours; Dekko has
    /// no glass keys, so these inform the editor preview only.
    pub glass_opacity: f64,
    pub glass_blur: f64,
    pub glass_radius: f64,
}

pub fn theme_from_rice(tokens: &ThemeTokens, material: Option<&MaterialLayer>) -> KioskTheme {
    let color = |names: &[&str], fallback: &str| -> String {
        names
            .iter()
            .find_map(|name| tokens.colors.get(*name))
            .filter(|value| is_hex_color(value))
            .cloned()
            .unwrap_or_else(|| fallback.to_string())
    };
    let glass = material.map(|m| &m.glass);
    KioskTheme {
        background: color(&["background", "surface"], "#10131c"),
        foreground: color(&["text", "foreground", "on-surface"], "#e8eaf2"),
        accent: color(&["accent", "primary"], "#8b7cf6"),
        red: color(&["error", "red", "destructive"], "#e5484d"),
        orange: color(&["warning", "orange"], "#f76b15"),
        yellow: color(&["yellow"], "#ffd60a"),
        green: color(&["success", "green"], "#46a758"),
        cyan: color(&["cyan", "info"], "#00a2c7"),
        purple: color(&["purple", "accent", "primary"], "#8e4ec6"),
        glass_opacity: glass.map(|g| g.opacity).unwrap_or(0.85),
        glass_blur: glass.map(|g| g.blur).unwrap_or(18.0),
        glass_radius: glass.map(|g| g.radius).unwrap_or(20.0),
    }
}

/// Per-page privacy statement: what the device shows, what leaves
/// the home network, and what is opt-in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PagePrivacy {
    pub page_id: String,
    pub shows: Vec<String>,
    pub leaves_home: Vec<String>,
    pub opt_in: Vec<String>,
    pub sensitive: bool,
    pub show_on_lock: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyManifest {
    pub pages: Vec<PagePrivacy>,
    pub push_values: Vec<String>,
    pub notes: Vec<String>,
}

pub fn privacy_manifest(layer: &KioskLayer) -> PrivacyManifest {
    let pages = layer
        .pages
        .iter()
        .map(|page| {
            let mut shows = vec![format!("page '{}' tiles and labels", page.name)];
            let mut leaves_home = Vec::new();
            let mut opt_in = Vec::new();
            match page.template {
                PageTemplate::Tasks => {
                    shows.push("task titles".into());
                    if layer.parts.tasks {
                        opt_in.push("tasks part enabled".into());
                    }
                }
                PageTemplate::Agents => {
                    shows.push("AI session names and limits".into());
                }
                PageTemplate::Standby => {
                    shows.push("clock and weather".into());
                    if layer.parts.meetings {
                        shows.push("meeting titles".into());
                        opt_in.push("meetings part enabled".into());
                    }
                }
                PageTemplate::Music => {
                    shows.push("track title and cover".into());
                    if layer.parts.music_lyrics {
                        leaves_home.push("lyrics request to lrclib.net while open".into());
                        opt_in.push("music lyrics enabled".into());
                    }
                }
                PageTemplate::Controls => {
                    shows.push("volume, outputs, system stats".into());
                    if layer.parts.recorder {
                        opt_in.push("screen recorder enabled".into());
                    }
                }
                PageTemplate::Shortcuts | PageTemplate::Custom => {}
            }
            if page.sensitive {
                opt_in.push("sensitive page opted in".into());
            }
            PagePrivacy {
                page_id: page.id.clone(),
                shows,
                leaves_home,
                opt_in,
                sensitive: page.sensitive,
                show_on_lock: page.show_on_lock,
            }
        })
        .collect();
    PrivacyManifest {
        pages,
        push_values: layer
            .push_values
            .iter()
            .map(|value| {
                format!(
                    "{} ({:?}, max {} bytes, stale after {}s{})",
                    value.id,
                    value.value_type,
                    value.max_bytes,
                    value.stale_after_seconds,
                    if value.sensitive { ", sensitive" } else { "" }
                )
            })
            .collect(),
        notes: vec![
            "Commands, URLs, paths and keys never leave the PC in the shared rice; \
             the device sends only a tile id and a gesture."
                .into(),
            "No token is stored in the deck model or the export.".into(),
            "Studio opens no server and no LAN listener; pairing and revocation \
             belong to PhoneBox."
                .into(),
            format!(
                "Dekko pins PhoneBox {PHONEBOX_PINNED_VERSION}; other versions are refused \
                 upstream."
            ),
        ],
    }
}

/// Result of planning a Dekko export: deterministic files plus a
/// report of what was included, excluded and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KioskExport {
    /// Relative path -> file content.
    pub files: Vec<(String, String)>,
    pub included_actions: Vec<String>,
    pub excluded_actions: Vec<String>,
    pub warnings: Vec<String>,
    pub privacy: PrivacyManifest,
}

fn tile_item(
    tile: &KioskTile,
    actions: &BTreeMap<&str, &RegisteredAction>,
    bindings: &BTreeMap<&str, &str>,
    confirmed: &[String],
    included: &mut Vec<String>,
    excluded: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> Option<Value> {
    let action = actions.get(tile.tap_action_id.as_str())?;
    let mut item = Map::new();
    item.insert("name".into(), json!(tile.label));
    if let Some(glyph) = &tile.glyph {
        item.insert("glyph".into(), json!(glyph));
    }
    if let Some(colours) = &tile.colours {
        item.insert("colours".into(), json!(colours));
    }
    match action.kind.dekko_key() {
        Some(key) => {
            let payload = bindings.get(action.id.as_str());
            if !confirmed.iter().any(|id| id == &action.id) {
                excluded.push(action.id.clone());
                warnings.push(format!(
                    "action '{}' excluded: payload not explicitly confirmed",
                    action.id
                ));
                return None;
            }
            match payload {
                Some(payload) if !payload.trim().is_empty() => {
                    item.insert(key.into(), json!(payload));
                    included.push(action.id.clone());
                }
                _ => {
                    excluded.push(action.id.clone());
                    warnings.push(format!(
                        "action '{}' excluded: confirmed but no local payload bound",
                        action.id
                    ));
                    return None;
                }
            }
        }
        None => {
            // Media/system live on Dekko's Controls page; a tile
            // for them cannot be a shortcut item.
            excluded.push(action.id.clone());
            warnings.push(format!(
                "action '{}' is {}: handled by Dekko Controls, not exported as a tile",
                action.id,
                action.kind.as_str()
            ));
            return None;
        }
    }
    if let Some(hold_id) = &tile.hold_action_id {
        warnings.push(format!(
            "tile '{}': hold action '{hold_id}' has no Dekko shortcut key; \
             Dekko hold semantics apply to the tap target",
            tile.id
        ));
    }
    Some(Value::Object(item))
}

/// Plan a Dekko/PhoneBox export. Pure and deterministic: same
/// inputs, same files. Nothing is installed and no port is opened;
/// the caller writes the files through a transactional plan.
pub fn plan_kiosk_export(
    layer: &KioskLayer,
    theme: &KioskTheme,
    bindings: &[LocalActionBinding],
    confirmed_action_ids: &[String],
) -> Result<KioskExport, Vec<ValidationError>> {
    let errors = layer.validate();
    if !errors.is_empty() {
        return Err(errors);
    }
    let actions: BTreeMap<&str, &RegisteredAction> =
        layer.actions.iter().map(|a| (a.id.as_str(), a)).collect();
    let binding_map: BTreeMap<&str, &str> = bindings
        .iter()
        .map(|b| (b.action_id.as_str(), b.payload.as_str()))
        .collect();

    let mut included: Vec<String> = Vec::new();
    let mut excluded: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    let tile_pages: Vec<&DeckPage> = layer
        .pages
        .iter()
        .filter(|p| p.template.is_tile_page())
        .collect();
    let mut shortcuts = Map::new();
    if let Some(first) = tile_pages.first() {
        let grid: Vec<Value> = first
            .tiles
            .iter()
            .filter_map(|tile| {
                tile_item(
                    tile,
                    &actions,
                    &binding_map,
                    confirmed_action_ids,
                    &mut included,
                    &mut excluded,
                    &mut warnings,
                )
            })
            .collect();
        shortcuts.insert("grid".into(), json!(grid));
        if !first.dock_tiles.is_empty() {
            let dock: Vec<Value> = first
                .dock_tiles
                .iter()
                .filter_map(|tile| {
                    tile_item(
                        tile,
                        &actions,
                        &binding_map,
                        confirmed_action_ids,
                        &mut included,
                        &mut excluded,
                        &mut warnings,
                    )
                })
                .collect();
            shortcuts.insert("dock".into(), json!(dock));
        }
        let more: Vec<Value> = tile_pages[1..]
            .iter()
            .map(|page| {
                let grid: Vec<Value> = page
                    .tiles
                    .iter()
                    .filter_map(|tile| {
                        tile_item(
                            tile,
                            &actions,
                            &binding_map,
                            confirmed_action_ids,
                            &mut included,
                            &mut excluded,
                            &mut warnings,
                        )
                    })
                    .collect();
                let mut entry = Map::new();
                entry.insert("name".into(), json!(page.name));
                entry.insert("grid".into(), json!(grid));
                if !page.dock_tiles.is_empty() {
                    let dock: Vec<Value> = page
                        .dock_tiles
                        .iter()
                        .filter_map(|tile| {
                            tile_item(
                                tile,
                                &actions,
                                &binding_map,
                                confirmed_action_ids,
                                &mut included,
                                &mut excluded,
                                &mut warnings,
                            )
                        })
                        .collect();
                    entry.insert("dock".into(), json!(dock));
                }
                Value::Object(entry)
            })
            .collect();
        if !more.is_empty() {
            shortcuts.insert("more".into(), json!(more));
        }
    }

    let beside = layer
        .devices
        .iter()
        .find(|d| d.kind == DeviceKind::TabletSplit)
        .and_then(|d| d.beside.clone())
        .unwrap_or_else(|| "auto".into());

    let config = json!({
        "$comment": format!(
            "Generated by ScarLiX Studio kiosk editor (Z1). Copy to ~/.config/dekko/config.json, \
             then run: dekko check && dekko install --dry-run. Dekko pins PhoneBox \
             {PHONEBOX_PINNED_VERSION}. Studio opened no server; pairing belongs to PhoneBox."
        ),
        "locale": layer.locale,
        "theme": {
            "background": theme.background,
            "foreground": theme.foreground,
            "accent": theme.accent,
            "red": theme.red,
            "orange": theme.orange,
            "yellow": theme.yellow,
            "green": theme.green,
            "cyan": theme.cyan,
            "purple": theme.purple,
        },
        "shortcuts": Value::Object(shortcuts),
        "tasks": { "enabled": layer.parts.tasks },
        "meetings": { "enabled": layer.parts.meetings },
        "recorder": { "enabled": layer.parts.recorder },
        "music": {
            "lyrics": layer.parts.music_lyrics,
            "openPage": layer.time_rules.music_page_on_play,
        },
        "tablet": { "beside": beside },
        "standby": {
            "onLock": layer.time_rules.standby_on_lock,
            "whenAway": layer.time_rules.standby_after_idle_minutes,
            "darkAfter": layer.time_rules.dark_after_minutes,
            "quotes": [],
        },
        "popups": { "sessions": layer.time_rules.agent_waiting_pill },
    });

    let privacy = privacy_manifest(layer);
    let mut config_text = serde_json::to_string_pretty(&config).expect("config serializes");
    config_text.push('\n');
    let mut privacy_text = serde_json::to_string_pretty(&privacy).expect("privacy serializes");
    privacy_text.push('\n');
    let readme = format!(
        "# ScarLiX kiosk deck export\n\n\
         1. Install PhoneBox {PHONEBOX_PINNED_VERSION} and Dekko yourself; Studio installs nothing.\n\
         2. Copy `dekko/config.json` to `~/.config/dekko/config.json` (keep a backup).\n\
         3. Run `dekko check`, then `dekko install --dry-run`, read the diff, then `dekko install`.\n\
         4. Pair the device in PhoneBox; revoke it there when done.\n\n\
         Included actions: {}\nExcluded actions: {}\n\n\
         Rollback: restore the previous config.json and run `dekko install` again.\n\
         niri is untested upstream; verify tap/hold, standby on lock and theme on the real device.\n",
        if included.is_empty() {
            "none".into()
        } else {
            included.join(", ")
        },
        if excluded.is_empty() {
            "none".into()
        } else {
            excluded.join(", ")
        },
    );

    included.sort();
    included.dedup();
    excluded.sort();
    excluded.dedup();
    warnings.sort();
    warnings.dedup();

    Ok(KioskExport {
        files: vec![
            ("dekko/config.json".into(), config_text),
            ("privacy-manifest.json".into(), privacy_text),
            ("README.md".into(), readme),
        ],
        included_actions: included,
        excluded_actions: excluded,
        warnings,
        privacy,
    })
}

/// Built-in starter deck: phone + tablet, shortcuts/controls/
/// standby/music pages, registered actions without payloads.
pub fn default_kiosk_layer() -> KioskLayer {
    let action = |id: &str, label: &str, kind: ActionKind, destructive: bool| RegisteredAction {
        id: id.into(),
        label: label.into(),
        kind,
        destructive,
    };
    let tile = |id: &str, label: &str, glyph: &str, tap: &str| KioskTile {
        id: id.into(),
        label: label.into(),
        glyph: Some(glyph.into()),
        colours: None,
        tap_action_id: tap.into(),
        hold_action_id: None,
        confirm: ConfirmGesture::None,
    };
    KioskLayer {
        devices: vec![
            DeviceProfile {
                id: "phone".into(),
                label: "Phone".into(),
                kind: DeviceKind::PhoneLandscape,
                width: 915.0,
                height: 412.0,
                safe_area: SafeArea::default(),
                touch_target_px: 56.0,
                oled: true,
                pixel_shift: true,
                dim_after_minutes: 5,
                canvas_x: 1240.0,
                canvas_y: 560.0,
                beside: None,
            },
            DeviceProfile {
                id: "tablet".into(),
                label: "Tablet".into(),
                kind: DeviceKind::TabletSplit,
                width: 1280.0,
                height: 800.0,
                safe_area: SafeArea::default(),
                touch_target_px: 56.0,
                oled: false,
                pixel_shift: false,
                dim_after_minutes: 10,
                canvas_x: 1240.0,
                canvas_y: 120.0,
                beside: Some("auto".into()),
            },
        ],
        pages: vec![
            DeckPage {
                id: "shortcuts".into(),
                name: "Shortcuts".into(),
                template: PageTemplate::Shortcuts,
                device_id: Some("phone".into()),
                tiles: vec![
                    tile("terminal", "Terminal", "terminal", "open-terminal"),
                    tile("browser", "Browser", "globe", "open-browser"),
                    tile("editor", "Editor", "code", "open-editor"),
                    tile("files", "Files", "folder", "open-files"),
                ],
                dock_tiles: vec![tile("music", "Music", "music", "open-music")],
                left: None,
                right: Some("music".into()),
                up: Some("controls".into()),
                down: Some("standby".into()),
                sensitive: false,
                opt_in: false,
                show_on_lock: false,
            },
            DeckPage {
                id: "controls".into(),
                name: "Controls".into(),
                template: PageTemplate::Controls,
                device_id: Some("phone".into()),
                tiles: vec![],
                dock_tiles: vec![],
                left: None,
                right: None,
                up: None,
                down: Some("shortcuts".into()),
                sensitive: false,
                opt_in: false,
                show_on_lock: false,
            },
            DeckPage {
                id: "standby".into(),
                name: "Standby".into(),
                template: PageTemplate::Standby,
                device_id: Some("phone".into()),
                tiles: vec![],
                dock_tiles: vec![],
                left: None,
                right: None,
                up: Some("shortcuts".into()),
                down: None,
                sensitive: false,
                opt_in: false,
                show_on_lock: true,
            },
            DeckPage {
                id: "music".into(),
                name: "Music".into(),
                template: PageTemplate::Music,
                device_id: Some("phone".into()),
                tiles: vec![],
                dock_tiles: vec![],
                left: Some("shortcuts".into()),
                right: None,
                up: Some("controls".into()),
                down: Some("standby".into()),
                sensitive: false,
                opt_in: false,
                show_on_lock: false,
            },
        ],
        actions: vec![
            action("open-terminal", "Open terminal", ActionKind::OpenApp, false),
            action("open-browser", "Open browser", ActionKind::OpenApp, false),
            action("open-editor", "Open editor", ActionKind::OpenApp, false),
            action("open-files", "Open files", ActionKind::OpenApp, false),
            action("open-music", "Open music", ActionKind::OpenApp, false),
            action("lock-pc", "Lock PC", ActionKind::System, true),
        ],
        push_values: vec![
            PushValue {
                id: "cpu".into(),
                label: "CPU".into(),
                value_type: PushValueType::Percent,
                source_widget_id: "system".into(),
                max_bytes: 1024,
                stale_after_seconds: 10,
                sensitive: false,
            },
            PushValue {
                id: "weather".into(),
                label: "Weather".into(),
                value_type: PushValueType::Text,
                source_widget_id: "weather".into(),
                max_bytes: 4096,
                stale_after_seconds: 1800,
                sensitive: false,
            },
        ],
        time_rules: KioskTimeRules::default(),
        parts: KioskParts::default(),
        locale: "sk-SK".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> KioskTheme {
        KioskTheme {
            background: "#10131c".into(),
            foreground: "#e8eaf2".into(),
            accent: "#8b7cf6".into(),
            red: "#e5484d".into(),
            orange: "#f76b15".into(),
            yellow: "#ffd60a".into(),
            green: "#46a758".into(),
            cyan: "#00a2c7".into(),
            purple: "#8e4ec6".into(),
            glass_opacity: 0.85,
            glass_blur: 18.0,
            glass_radius: 20.0,
        }
    }

    #[test]
    fn default_layer_validates() {
        let layer = default_kiosk_layer();
        assert!(layer.validate().is_empty(), "{:?}", layer.validate());
    }

    #[test]
    fn export_without_confirmation_contains_no_payload() {
        let layer = default_kiosk_layer();
        let bindings = vec![LocalActionBinding {
            action_id: "open-terminal".into(),
            payload: "secret-command --token hunter2".into(),
        }];
        let export = plan_kiosk_export(&layer, &theme(), &bindings, &[]).unwrap();
        let all: String = export.files.iter().map(|(_, c)| c.as_str()).collect();
        assert!(!all.contains("hunter2"));
        assert!(!all.contains("secret-command"));
        assert!(export.excluded_actions.contains(&"open-terminal".into()));
    }

    #[test]
    fn confirmed_payload_exports_as_dekko_item() {
        let layer = default_kiosk_layer();
        let bindings = vec![LocalActionBinding {
            action_id: "open-terminal".into(),
            payload: "alacritty".into(),
        }];
        let export =
            plan_kiosk_export(&layer, &theme(), &bindings, &["open-terminal".into()]).unwrap();
        let config = &export.files[0].1;
        assert!(config.contains("\"app\": \"alacritty\""), "{config}");
        assert!(config.contains("\"onLock\": true"));
        assert!(export.included_actions.contains(&"open-terminal".into()));
        // Deterministic: same inputs, same files.
        let again =
            plan_kiosk_export(&layer, &theme(), &bindings, &["open-terminal".into()]).unwrap();
        assert_eq!(export.files, again.files);
    }

    #[test]
    fn destructive_and_sensitive_rules_are_hard() {
        let mut layer = default_kiosk_layer();
        layer.pages[0].tiles.push(KioskTile {
            id: "lock".into(),
            label: "Lock".into(),
            glyph: Some("lock".into()),
            colours: None,
            tap_action_id: "lock-pc".into(),
            hold_action_id: None,
            confirm: ConfirmGesture::None,
        });
        layer.pages.push(DeckPage {
            id: "tasks".into(),
            name: "Tasks".into(),
            template: PageTemplate::Tasks,
            device_id: None,
            tiles: vec![],
            dock_tiles: vec![],
            left: None,
            right: None,
            up: None,
            down: None,
            sensitive: true,
            opt_in: false,
            show_on_lock: true,
        });
        let errors = layer.validate();
        assert!(errors.iter().any(|e| e.message.contains("destructive")));
        assert!(errors.iter().any(|e| e.message.contains("opt-in")));
        assert!(errors.iter().any(|e| e.message.contains("locked")));
        assert!(plan_kiosk_export(&layer, &theme(), &[], &[]).is_err());
    }

    #[test]
    fn unknown_action_and_push_limits_rejected() {
        let mut layer = default_kiosk_layer();
        layer.pages[0].tiles[0].tap_action_id = "nope".into();
        layer.push_values[0].max_bytes = PUSH_VALUE_MAX_BYTES + 1;
        let errors = layer.validate();
        assert!(errors
            .iter()
            .any(|e| e.message.contains("unknown registered")));
        assert!(errors.iter().any(|e| e.message.contains("push limit")));
    }

    #[test]
    fn privacy_manifest_reports_opt_ins() {
        let mut layer = default_kiosk_layer();
        layer.parts.music_lyrics = true;
        let manifest = privacy_manifest(&layer);
        let music = manifest
            .pages
            .iter()
            .find(|p| p.page_id == "music")
            .unwrap();
        assert!(music.leaves_home.iter().any(|s| s.contains("lrclib")));
        assert!(manifest.notes.iter().any(|n| n.contains("no LAN listener")));
    }
}
