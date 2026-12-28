//! Spatial desktop runtime model (Milestone Y): a zoomable
//! overview/launcher overlay, per-workspace ambience and topic
//! spaces, pins, and a shader wallpaper that reacts and then
//! sleeps (0 frames at rest).
//!
//! Honest boundary, by construction: the overview is an overlay
//! *above* the desktop. It zooms cards/previews of workspaces and
//! windows; it does not zoom live windows. Only a canvas
//! compositor (driftwm, Milestone X) zooms live windows. The
//! export therefore generates a Quickshell overview overlay plus
//! a spaces/shader description, and every target degradation is
//! named in the export warnings instead of promised away.
//!
//! Power model: an animated shader wallpaper must declare an fps
//! cap and a sleep-after-idle budget. Validation rejects an
//! always-animating wallpaper, fps above 60, and audio reaction
//! without an explicit opt-in. `shader_state` is a pure function:
//! gaming, lock and reduced motion always win over animation,
//! and a sleeping/static/off shader renders exactly 0 fps.

use serde::{Deserialize, Serialize};

use crate::validate::{is_hex_color, is_safe_text, ValidationError};

pub const MAX_SPACES: usize = 24;
pub const MAX_PINS: usize = 64;
pub const MAX_OVERVIEW_WINDOWS: u32 = 256;
pub const SHADER_FPS_MAX: u32 = 60;
/// An animated wallpaper that never sleeps is a battery bug, not
/// a feature: sleep budget is mandatory and bounded.
pub const SHADER_SLEEP_MAX_SECONDS: u32 = 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverviewTrigger {
    Shortcut,
    HotCorner,
    EdgeSwipe,
    Launcher,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverviewLayout {
    /// Workspace cards on a zoomable canvas plate.
    Canvas,
    /// Plain grid of workspace cards.
    Grid,
    /// Cube metaphor as a visual overview only; never a binding
    /// to a compositor fork.
    CubeVisual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SemanticLevel {
    /// Far out: workspace cards only.
    Cards,
    /// Mid: cards plus window titles.
    Titles,
    /// Close: live values and dimensions.
    Live,
}

/// Zoomable overview/launcher overlay intent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewLayer {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub trigger: OverviewTrigger,
    pub layout: OverviewLayout,
    /// Zoom range of the overview plate (not of live windows).
    pub zoom_min: f64,
    pub zoom_max: f64,
    pub zoom_default: f64,
    /// Zoom at/above which window titles appear.
    pub titles_at_zoom: f64,
    /// Zoom at/above which live values appear.
    pub live_at_zoom: f64,
    #[serde(default)]
    pub search: bool,
    #[serde(default)]
    pub show_window_titles: bool,
    /// Cap on cards rendered at once; the rest collapse into a
    /// count, so a runaway session cannot melt the overlay.
    pub max_windows: u32,
    /// Open/close animation budget, ms. 0 = instant.
    pub animation_ms: u32,
    /// Reduced motion always wins: no zoom flight, instant cut.
    #[serde(default = "default_true")]
    pub respect_reduced_motion: bool,
}

fn default_true() -> bool {
    true
}

impl OverviewLayer {
    pub fn clamp_zoom(&self, zoom: f64) -> f64 {
        if !zoom.is_finite() {
            return self.zoom_default;
        }
        zoom.clamp(self.zoom_min, self.zoom_max)
    }

    pub fn semantic_level(&self, zoom: f64) -> SemanticLevel {
        let zoom = self.clamp_zoom(zoom);
        if zoom >= self.live_at_zoom {
            SemanticLevel::Live
        } else if zoom >= self.titles_at_zoom {
            SemanticLevel::Titles
        } else {
            SemanticLevel::Cards
        }
    }

    /// Effective animation time: reduced motion or a disabled
    /// overview means an instant cut, never a flight.
    pub fn effective_animation_ms(&self, reduced_motion: bool) -> u32 {
        if !self.enabled || (reduced_motion && self.respect_reduced_motion) {
            0
        } else {
            self.animation_ms
        }
    }
}

/// Ambience of one workspace: light, not layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ambience {
    pub accent: String,
    /// Wallpaper tint colour and strength 0..=1.
    pub tint: String,
    pub tint_strength: f64,
    /// Colour temperature intent in kelvin, 2700..=6500.
    pub temperature_k: u32,
    /// Dim factor for inactive windows in this space, 0..=1.
    #[serde(default)]
    pub inactive_dim: f64,
}

/// One workspace as a place: ambience plus an optional topic
/// (folder label + plain app names). Apps are plain names only,
/// never command lines, exactly like rice autostart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicSpace {
    pub id: String,
    pub label: String,
    /// Compositor workspace name this space describes.
    pub workspace: String,
    pub glyph: String,
    pub ambience: Ambience,
    /// Topic folder label shown in the overview (a label, never
    /// a path the shell would open by itself).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_label: Option<String>,
    #[serde(default)]
    pub apps: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PinScope {
    /// Pinned to the canvas plate: moves/zooms with the overview.
    Canvas,
    /// Pinned to the screen: fixed HUD position, ignores zoom.
    Screen,
}

/// A widget pinned either to the canvas or to the screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpatialPin {
    pub id: String,
    pub widget_kind: String,
    pub scope: PinScope,
    /// Space the pin belongs to; absent = every space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_id: Option<String>,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShaderKind {
    None,
    Gradient,
    Aurora,
    Rain,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShaderReaction {
    None,
    Pointer,
    Time,
    /// Audio reaction reads the output level: explicit opt-in.
    Audio,
}

/// Shader wallpaper that reacts, then sleeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShaderWallpaper {
    pub kind: ShaderKind,
    pub reaction: ShaderReaction,
    /// Frame cap while active. 0 only for `kind: none`.
    pub fps_cap: u32,
    /// Sleep after this many idle seconds. Mandatory > 0 for an
    /// animated shader; sleeping renders 0 frames.
    pub sleep_after_seconds: u32,
    /// Render scale 0.25..=1.0; lower is cheaper on an iGPU.
    pub resolution_scale: f64,
    #[serde(default)]
    pub audio_opt_in: bool,
    /// Gaming mode turns the shader off entirely.
    #[serde(default = "default_true")]
    pub off_in_gaming: bool,
    /// Reduced motion renders one static frame, then sleeps.
    #[serde(default = "default_true")]
    pub static_on_reduced_motion: bool,
    pub colors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShaderState {
    Active,
    Sleeping,
    Static,
    Off,
}

impl ShaderWallpaper {
    /// Pure power decision. Order matters: off conditions first,
    /// then reduced motion, then idle sleep, then active.
    pub fn state(
        &self,
        idle_seconds: u32,
        gaming: bool,
        locked: bool,
        reduced_motion: bool,
    ) -> ShaderState {
        if self.kind == ShaderKind::None || locked || (gaming && self.off_in_gaming) {
            return ShaderState::Off;
        }
        if reduced_motion && self.static_on_reduced_motion {
            return ShaderState::Static;
        }
        if idle_seconds >= self.sleep_after_seconds {
            return ShaderState::Sleeping;
        }
        ShaderState::Active
    }

    /// Frames per second actually rendered: exactly 0 unless
    /// active. This is the "0 frames at rest" contract.
    pub fn effective_fps(
        &self,
        idle_seconds: u32,
        gaming: bool,
        locked: bool,
        reduced_motion: bool,
    ) -> u32 {
        match self.state(idle_seconds, gaming, locked, reduced_motion) {
            ShaderState::Active => self.fps_cap,
            _ => 0,
        }
    }
}

/// The whole spatial layer of a rice (Milestone Y).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpatialLayer {
    pub overview: OverviewLayer,
    #[serde(default)]
    pub spaces: Vec<TopicSpace>,
    #[serde(default)]
    pub pins: Vec<SpatialPin>,
    pub shader: ShaderWallpaper,
}

fn is_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && value
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
}

fn is_plain_app_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

fn err(errors: &mut Vec<ValidationError>, path: String, message: &str) {
    errors.push(ValidationError::new(path, message.to_string()));
}

impl SpatialLayer {
    pub fn validate(&self) -> Vec<ValidationError> {
        self.validate_at("spatial")
    }

    pub(crate) fn validate_at(&self, prefix: &str) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let o = &self.overview;
        let at = |p: &str| format!("{prefix}.{p}");
        if !(0.1..=1.0).contains(&o.zoom_min) || !o.zoom_min.is_finite() {
            err(&mut errors, at("overview.zoomMin"), "must be 0.1..=1.0");
        }
        if !(1.0..=8.0).contains(&o.zoom_max) || !o.zoom_max.is_finite() {
            err(&mut errors, at("overview.zoomMax"), "must be 1.0..=8.0");
        }
        if o.zoom_min >= o.zoom_max {
            err(&mut errors, at("overview.zoomMin"), "must be below zoomMax");
        }
        if !(o.zoom_min..=o.zoom_max).contains(&o.zoom_default) {
            err(
                &mut errors,
                at("overview.zoomDefault"),
                "must lie inside the zoom range",
            );
        }
        if o.titles_at_zoom < o.zoom_min || o.live_at_zoom <= o.titles_at_zoom {
            err(
                &mut errors,
                at("overview.titlesAtZoom"),
                "semantic thresholds must increase: titles below live",
            );
        }
        if o.live_at_zoom > o.zoom_max {
            err(
                &mut errors,
                at("overview.liveAtZoom"),
                "must not exceed zoomMax, or live level is unreachable",
            );
        }
        if o.max_windows == 0 || o.max_windows > MAX_OVERVIEW_WINDOWS {
            err(&mut errors, at("overview.maxWindows"), "must be 1..=256");
        }
        if o.animation_ms > 2000 {
            err(
                &mut errors,
                at("overview.animationMs"),
                "must be at most 2000 ms; an overview is a glance, not a film",
            );
        }

        if self.spaces.len() > MAX_SPACES {
            err(&mut errors, at("spaces"), "at most 24 spaces");
        }
        let mut space_ids = Vec::new();
        for (i, space) in self.spaces.iter().enumerate() {
            let p = format!("{prefix}.spaces[{i}]");
            if !is_id(&space.id) {
                err(&mut errors, format!("{p}.id"), "must be a slug id");
            }
            if space_ids.contains(&space.id) {
                err(&mut errors, format!("{p}.id"), "duplicate space id");
            }
            space_ids.push(space.id.clone());
            if !is_safe_text(&space.label, 64) || space.label.trim().is_empty() {
                err(&mut errors, format!("{p}.label"), "required bounded label");
            }
            if !is_safe_text(&space.workspace, 64) || space.workspace.trim().is_empty() {
                err(
                    &mut errors,
                    format!("{p}.workspace"),
                    "required workspace name",
                );
            }
            if !is_safe_text(&space.glyph, 32) {
                err(&mut errors, format!("{p}.glyph"), "bounded glyph name");
            }
            if !is_hex_color(&space.ambience.accent) {
                err(
                    &mut errors,
                    format!("{p}.ambience.accent"),
                    "must be a hex colour",
                );
            }
            if !is_hex_color(&space.ambience.tint) {
                err(
                    &mut errors,
                    format!("{p}.ambience.tint"),
                    "must be a hex colour",
                );
            }
            if !(0.0..=1.0).contains(&space.ambience.tint_strength) {
                err(
                    &mut errors,
                    format!("{p}.ambience.tintStrength"),
                    "must be 0..=1",
                );
            }
            if !(2700..=6500).contains(&space.ambience.temperature_k) {
                err(
                    &mut errors,
                    format!("{p}.ambience.temperatureK"),
                    "must be 2700..=6500 K",
                );
            }
            if !(0.0..=0.9).contains(&space.ambience.inactive_dim) {
                err(
                    &mut errors,
                    format!("{p}.ambience.inactiveDim"),
                    "must be 0..=0.9; a space must stay readable",
                );
            }
            if let Some(topic) = &space.topic_label {
                if !is_safe_text(topic, 128) || topic.contains("://") {
                    err(
                        &mut errors,
                        format!("{p}.topicLabel"),
                        "a label only, never a URL or path to open",
                    );
                }
            }
            if space.apps.len() > 16 {
                err(&mut errors, format!("{p}.apps"), "at most 16 apps");
            }
            for app in &space.apps {
                if !is_plain_app_name(app) {
                    err(
                        &mut errors,
                        format!("{p}.apps"),
                        "plain application names only, never command lines",
                    );
                }
            }
        }

        if self.pins.len() > MAX_PINS {
            err(&mut errors, at("pins"), "at most 64 pins");
        }
        let mut pin_ids = Vec::new();
        for (i, pin) in self.pins.iter().enumerate() {
            let p = format!("{prefix}.pins[{i}]");
            if !is_id(&pin.id) || pin_ids.contains(&pin.id) {
                err(&mut errors, format!("{p}.id"), "unique slug id required");
            }
            pin_ids.push(pin.id.clone());
            if !is_id(&pin.widget_kind) {
                err(
                    &mut errors,
                    format!("{p}.widgetKind"),
                    "must be a widget kind id",
                );
            }
            if let Some(space_id) = &pin.space_id {
                if !space_ids.contains(space_id) {
                    err(
                        &mut errors,
                        format!("{p}.spaceId"),
                        "references an unknown space",
                    );
                }
            }
            if !pin.x.is_finite()
                || !pin.y.is_finite()
                || pin.x.abs() > 16384.0
                || pin.y.abs() > 16384.0
            {
                err(&mut errors, format!("{p}.x"), "bounded finite position");
            }
        }

        let s = &self.shader;
        if s.kind != ShaderKind::None {
            if s.fps_cap == 0 || s.fps_cap > SHADER_FPS_MAX {
                err(
                    &mut errors,
                    at("shader.fpsCap"),
                    "animated shader needs an fps cap of 1..=60",
                );
            }
            if s.sleep_after_seconds == 0 || s.sleep_after_seconds > SHADER_SLEEP_MAX_SECONDS {
                err(
                    &mut errors,
                    at("shader.sleepAfterSeconds"),
                    "animated shader must sleep after idle (1..=3600 s); 0 frames at rest",
                );
            }
            if s.colors.len() < 2 || s.colors.len() > 6 {
                err(&mut errors, at("shader.colors"), "2..=6 colours");
            }
            for color in &s.colors {
                if !is_hex_color(color) {
                    err(&mut errors, at("shader.colors"), "hex colours only");
                }
            }
        }
        if !(0.25..=1.0).contains(&s.resolution_scale) {
            err(
                &mut errors,
                at("shader.resolutionScale"),
                "must be 0.25..=1.0",
            );
        }
        if s.reaction == ShaderReaction::Audio && !s.audio_opt_in {
            err(
                &mut errors,
                at("shader.audioOptIn"),
                "audio reaction requires explicit opt-in",
            );
        }
        errors
    }
}

/// Default spatial layer: overview on shortcut, Dev/Gaming/Family
/// topic spaces matching the featured templates, aurora shader
/// that sleeps after a minute idle.
pub fn default_spatial_layer() -> SpatialLayer {
    let space = |id: &str,
                 label: &str,
                 workspace: &str,
                 glyph: &str,
                 accent: &str,
                 tint: &str,
                 topic: &str,
                 apps: &[&str]| TopicSpace {
        id: id.into(),
        label: label.into(),
        workspace: workspace.into(),
        glyph: glyph.into(),
        ambience: Ambience {
            accent: accent.into(),
            tint: tint.into(),
            tint_strength: 0.18,
            temperature_k: 4500,
            inactive_dim: 0.15,
        },
        topic_label: Some(topic.into()),
        apps: apps.iter().map(|a| a.to_string()).collect(),
    };
    SpatialLayer {
        overview: OverviewLayer {
            enabled: true,
            trigger: OverviewTrigger::Shortcut,
            layout: OverviewLayout::Canvas,
            zoom_min: 0.25,
            zoom_max: 3.0,
            zoom_default: 0.8,
            titles_at_zoom: 0.7,
            live_at_zoom: 1.4,
            search: true,
            show_window_titles: true,
            max_windows: 64,
            animation_ms: 220,
            respect_reduced_motion: true,
        },
        spaces: vec![
            space(
                "dev",
                "Dev",
                "dev",
                "code",
                "#a78bfa",
                "#2a1e4f",
                "ScarLiX Studio",
                &["code", "alacritty", "firefox"],
            ),
            space(
                "gaming",
                "Gaming",
                "gaming",
                "gamepad",
                "#fb923c",
                "#3a1c0d",
                "Games",
                &["steam"],
            ),
            space(
                "family",
                "Family",
                "family",
                "home",
                "#4ade80",
                "#123524",
                "Family",
                &["firefox"],
            ),
        ],
        pins: vec![
            SpatialPin {
                id: "clock-hud".into(),
                widget_kind: "clock".into(),
                scope: PinScope::Screen,
                space_id: None,
                x: 1480.0,
                y: 24.0,
            },
            SpatialPin {
                id: "sysmon-dev".into(),
                widget_kind: "sysmon".into(),
                scope: PinScope::Canvas,
                space_id: Some("dev".into()),
                x: 120.0,
                y: 640.0,
            },
        ],
        shader: ShaderWallpaper {
            kind: ShaderKind::Aurora,
            reaction: ShaderReaction::Pointer,
            fps_cap: 30,
            sleep_after_seconds: 60,
            resolution_scale: 0.5,
            audio_opt_in: false,
            off_in_gaming: true,
            static_on_reduced_motion: true,
            colors: vec!["#1b1035".into(), "#6d28d9".into(), "#22d3ee".into()],
        },
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpatialExportFile {
    pub path: String,
    pub contents: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpatialExport {
    pub files: Vec<SpatialExportFile>,
    pub warnings: Vec<String>,
}

fn hex_to_glsl(hex: &str) -> String {
    let h = hex.trim_start_matches('#');
    let parse = |i: usize| {
        u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64 / 255.0
    };
    format!("vec3({:.3}, {:.3}, {:.3})", parse(0), parse(2), parse(4))
}

/// Deterministic export: Quickshell overview overlay QML, spaces
/// JSON, shader fragment and a README naming every degradation.
/// Pure data out; nothing is applied to a live desktop here.
pub fn plan_spatial_export(layer: &SpatialLayer) -> Result<SpatialExport, Vec<ValidationError>> {
    let errors = layer.validate();
    if !errors.is_empty() {
        return Err(errors);
    }
    let o = &layer.overview;
    let mut warnings = vec![
        "overview zooms workspace/window cards, not live windows; live-window zoom needs a canvas compositor (driftwm)".to_string(),
        "shader wallpaper renders only while active and sleeps to 0 fps at idle, on lock and in gaming mode".to_string(),
    ];
    if o.layout == OverviewLayout::CubeVisual {
        warnings.push(
            "cube is a visual overview metaphor only, not bound to any compositor fork".to_string(),
        );
    }
    if layer.shader.reaction == ShaderReaction::Audio {
        warnings.push(
            "audio reaction reads the output level only; no recording, no network".to_string(),
        );
    }

    let spaces_json = serde_json::to_string_pretty(&serde_json::json!({
        "format": "scarlix.spatial",
        "version": "1.0.0",
        "overview": layer.overview,
        "spaces": layer.spaces,
        "pins": layer.pins,
        "shader": layer.shader,
    }))
    .expect("spatial layer serializes");

    let cards: Vec<String> = layer
        .spaces
        .iter()
        .map(|s| {
            format!(
                "        SpaceCard {{ label: {:?}; workspace: {:?}; accent: {:?} }}",
                s.label, s.workspace, s.ambience.accent
            )
        })
        .collect();
    let qml = format!(
        "// Generated by ScarLiX Studio (Milestone Y). Overview overlay:\n\
         // zooms cards, never live windows. Reduced motion = instant cut.\n\
         import QtQuick\n\
         import Quickshell\n\
         import Quickshell.Wayland\n\n\
         PanelWindow {{\n\
         \x20   anchors {{ top: true; bottom: true; left: true; right: true }}\n\
         \x20   color: \"transparent\"\n\
         \x20   visible: false // toggled by the overview shortcut\n\
         \x20   property real zoom: {zoom_default}\n\
         \x20   property real zoomMin: {zoom_min}\n\
         \x20   property real zoomMax: {zoom_max}\n\
         \x20   property int animationMs: {animation_ms}\n\
         \x20   Flickable {{\n\
         \x20       anchors.fill: parent\n\
         \x20       contentWidth: plate.width * zoom\n\
         \x20       contentHeight: plate.height * zoom\n\
         \x20       Item {{\n\
         \x20           id: plate\n\
         \x20           width: 1600; height: 900\n\
         \x20           scale: zoom\n\
         \x20           transformOrigin: Item.TopLeft\n\
         \x20           Row {{\n\
         \x20               spacing: 24\n{cards}\n\
         \x20           }}\n\
         \x20       }}\n\
         \x20   }}\n\
         }}\n",
        zoom_default = o.zoom_default,
        zoom_min = o.zoom_min,
        zoom_max = o.zoom_max,
        animation_ms = o.animation_ms,
        cards = cards.join("\n"),
    );

    let colors: Vec<String> = layer.shader.colors.iter().map(|c| hex_to_glsl(c)).collect();
    let frag = format!(
        "// Generated by ScarLiX Studio (Milestone Y). {kind:?} shader wallpaper.\n\
         // Host contract: stop rendering when idle > {sleep}s, on lock,\n\
         // in gaming mode, or as one static frame under reduced motion.\n\
         // Active fps cap: {fps}. Resolution scale: {scale}.\n\
         precision highp float;\n\
         uniform float u_time;\n\
         uniform vec2 u_resolution;\n\
         uniform vec2 u_pointer;\n\
         void main() {{\n\
         \x20   vec2 uv = gl_FragCoord.xy / u_resolution;\n\
         \x20   float wave = 0.5 + 0.5 * sin(uv.x * 6.2831 + u_time * 0.15 + uv.y * 3.0);\n\
         \x20   vec3 col = mix({c0}, {c1}, wave);\n\
         \x20   gl_FragColor = vec4(col, 1.0);\n\
         }}\n",
        kind = layer.shader.kind,
        sleep = layer.shader.sleep_after_seconds,
        fps = layer.shader.fps_cap,
        scale = layer.shader.resolution_scale,
        c0 = colors
            .first()
            .cloned()
            .unwrap_or_else(|| "vec3(0.0)".into()),
        c1 = colors.get(1).cloned().unwrap_or_else(|| "vec3(0.2)".into()),
    );

    let readme = format!(
        "# Spatial desktop export (Milestone Y)\n\n\
         - `quickshell/scarlix-overview.qml` — zoomable overview overlay\n  (cards, not live windows; live zoom needs driftwm).\n\
         - `spatial/spaces.json` — overview, {} topic spaces, {} pins, shader.\n\
         - `spatial/wallpaper.frag` — shader wallpaper; host must sleep it\n  after {} idle seconds (0 fps at rest), off on lock/gaming.\n\n\
         Nothing here is applied automatically. Live behaviour on\n\
         Vega 11 (overview flight, shader cost, motion comfort) is a\n\
         hardware-verification gate, not claimed by this export.\n",
        layer.spaces.len(),
        layer.pins.len(),
        layer.shader.sleep_after_seconds,
    );

    Ok(SpatialExport {
        files: vec![
            SpatialExportFile {
                path: "quickshell/scarlix-overview.qml".into(),
                contents: qml,
            },
            SpatialExportFile {
                path: "spatial/spaces.json".into(),
                contents: format!("{spaces_json}\n"),
            },
            SpatialExportFile {
                path: "spatial/wallpaper.frag".into(),
                contents: frag,
            },
            SpatialExportFile {
                path: "spatial/README.md".into(),
                contents: readme,
            },
        ],
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layer_is_valid() {
        assert!(default_spatial_layer().validate().is_empty());
    }

    #[test]
    fn semantic_zoom_levels() {
        let layer = default_spatial_layer();
        assert_eq!(layer.overview.semantic_level(0.3), SemanticLevel::Cards);
        assert_eq!(layer.overview.semantic_level(0.8), SemanticLevel::Titles);
        assert_eq!(layer.overview.semantic_level(2.0), SemanticLevel::Live);
        assert_eq!(layer.overview.clamp_zoom(99.0), 3.0);
        assert_eq!(layer.overview.clamp_zoom(f64::NAN), 0.8);
    }

    #[test]
    fn shader_sleeps_to_zero_fps() {
        let layer = default_spatial_layer();
        let s = &layer.shader;
        assert_eq!(s.effective_fps(0, false, false, false), 30);
        assert_eq!(s.effective_fps(60, false, false, false), 0);
        assert_eq!(s.state(600, false, false, false), ShaderState::Sleeping);
        assert_eq!(s.state(0, true, false, false), ShaderState::Off);
        assert_eq!(s.state(0, false, true, false), ShaderState::Off);
        assert_eq!(s.state(0, false, false, true), ShaderState::Static);
        assert_eq!(s.effective_fps(0, false, false, true), 0);
    }

    #[test]
    fn always_animating_shader_is_rejected() {
        let mut layer = default_spatial_layer();
        layer.shader.sleep_after_seconds = 0;
        assert!(!layer.validate().is_empty());
        let mut layer = default_spatial_layer();
        layer.shader.fps_cap = 240;
        assert!(!layer.validate().is_empty());
        let mut layer = default_spatial_layer();
        layer.shader.reaction = ShaderReaction::Audio;
        assert!(!layer.validate().is_empty(), "audio needs opt-in");
        layer.shader.audio_opt_in = true;
        assert!(layer.validate().is_empty());
    }

    #[test]
    fn bad_spaces_and_pins_are_rejected() {
        let mut layer = default_spatial_layer();
        layer.spaces[0].apps = vec!["rm -rf /".into()];
        assert!(!layer.validate().is_empty());
        let mut layer = default_spatial_layer();
        layer.pins[0].space_id = Some("nope".into());
        assert!(!layer.validate().is_empty());
        let mut layer = default_spatial_layer();
        layer.spaces[1].id = layer.spaces[0].id.clone();
        assert!(!layer.validate().is_empty());
    }

    #[test]
    fn export_is_deterministic_and_honest() {
        let layer = default_spatial_layer();
        let a = plan_spatial_export(&layer).unwrap();
        let b = plan_spatial_export(&layer).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.files.len(), 4);
        assert!(a.warnings.iter().any(|w| w.contains("not live windows")));
        let qml = &a.files[0].contents;
        assert!(qml.contains("SpaceCard"));
        assert!(
            a.files[2].contents.contains("0 fps") || a.files[2].contents.contains("stop rendering")
        );
    }

    #[test]
    fn reduced_motion_cuts_animation() {
        let layer = default_spatial_layer();
        assert_eq!(layer.overview.effective_animation_ms(false), 220);
        assert_eq!(layer.overview.effective_animation_ms(true), 0);
    }
}
