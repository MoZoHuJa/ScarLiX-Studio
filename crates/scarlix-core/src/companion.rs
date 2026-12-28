//! Companion deck and advanced effects (Milestone Z): a
//! phone/tablet touch deck designed from the same rice model,
//! audio-reactive widgets, elastic drag physics and Lottie
//! motion widgets, with context pages (lock / meeting / agent).
//!
//! Honest boundary, by construction: Studio designs and exports
//! the deck; it does not run a LAN server and opens no listener.
//! Pairing, transport and revocation belong to an existing
//! companion runtime (the Z1 Dekko/PhoneBox export path) or a
//! future, separately approved Z2 runtime. Tiles carry
//! registered action ids and typed state bindings only — never
//! commands, URLs, paths or tokens — exactly like the kiosk
//! layer, so a shared rice is redacted by construction.
//!
//! Effects power model mirrors the shader wallpaper: audio
//! reaction requires explicit opt-in (microphone input needs a
//! second, separate opt-in), fps is capped, and every animated
//! effect sleeps to exactly 0 fps at idle, on lock and in
//! gaming mode. Reduced motion turns elastic drag and Lottie
//! playback into a static frame / instant cut. Lottie assets
//! are referenced by plain name only and never embedded or
//! fetched: the user supplies the file and its licence.

use serde::{Deserialize, Serialize};

use crate::validate::{is_hex_color, is_safe_text, ValidationError};

pub const MAX_DECK_PAGES: usize = 16;
pub const MAX_DECK_TILES_PER_PAGE: usize = 48;
pub const MAX_AUDIO_WIDGETS: usize = 16;
pub const MAX_LOTTIE_WIDGETS: usize = 32;
pub const EFFECT_FPS_MAX: u32 = 60;
pub const EFFECT_SLEEP_MAX_SECONDS: u32 = 3600;
/// A Lottie asset larger than this is a video, not a widget.
pub const LOTTIE_MAX_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeckDevice {
    Phone,
    Tablet,
}

/// Context a deck page is shown in. Priority is fixed and
/// safety-first: lock beats meeting beats agent beats gaming
/// beats idle beats normal, so a sensitive page can never win
/// over the lock page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeckContext {
    Normal,
    Idle,
    Gaming,
    Agent,
    Meeting,
    Lock,
}

impl DeckContext {
    pub fn priority(self) -> u8 {
        match self {
            DeckContext::Normal => 0,
            DeckContext::Idle => 1,
            DeckContext::Gaming => 2,
            DeckContext::Agent => 3,
            DeckContext::Meeting => 4,
            DeckContext::Lock => 5,
        }
    }
}

/// Typed state a tile displays, fed by widget-SDK push values.
/// The deck shows state; it never invents it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TileStateKind {
    #[default]
    None,
    Toggle,
    Slider,
    Value,
    Text,
}

/// One touch tile: a registered action id plus an optional
/// typed state binding. No payload ever travels in the rice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckTile {
    pub id: String,
    pub label: String,
    pub glyph: String,
    pub accent: String,
    /// Registered action id (resolved locally on the PC, like
    /// the kiosk layer); absent = display-only tile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    #[serde(default)]
    pub state_kind: TileStateKind,
    /// Widget-SDK push-value key feeding the state display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_key: Option<String>,
    /// Destructive actions need a hold/confirm gesture on the
    /// device, never a plain tap.
    #[serde(default)]
    pub requires_confirm: bool,
}

/// One deck page: a grid of tiles shown in one context.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionPage {
    pub id: String,
    pub label: String,
    pub context: DeckContext,
    pub columns: u32,
    #[serde(default)]
    pub tiles: Vec<DeckTile>,
}

/// The companion deck itself (design + export only; no server).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionDeck {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub device: DeckDevice,
    /// Idle seconds before the idle page wins over normal.
    pub idle_after_seconds: u32,
    #[serde(default)]
    pub pages: Vec<CompanionPage>,
}

fn default_true() -> bool {
    true
}

impl CompanionDeck {
    /// Pure page decision for a live context. The highest
    /// priority matching context wins; lock always wins, so a
    /// meeting/agent page is never shown on a locked PC.
    pub fn page_for_context(
        &self,
        locked: bool,
        meeting: bool,
        agent_active: bool,
        gaming: bool,
        idle_seconds: u32,
    ) -> Option<&CompanionPage> {
        let wanted = if locked {
            DeckContext::Lock
        } else if meeting {
            DeckContext::Meeting
        } else if agent_active {
            DeckContext::Agent
        } else if gaming {
            DeckContext::Gaming
        } else if idle_seconds >= self.idle_after_seconds {
            DeckContext::Idle
        } else {
            DeckContext::Normal
        };
        // Exact context first, then fall back down the priority
        // ladder to normal; never fall *up* into a more
        // sensitive context than the one that is live.
        self.pages
            .iter()
            .filter(|p| p.context.priority() <= wanted.priority())
            .max_by_key(|p| p.context.priority())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioVisual {
    Bars,
    Ring,
    Glow,
    Wave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioSource {
    /// Output level only; no recording.
    Output,
    /// Microphone level; needs its own separate opt-in.
    Input,
}

/// Audio-reactive widget intent. Level only, never audio data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioReactive {
    pub id: String,
    pub visual: AudioVisual,
    pub source: AudioSource,
    pub bands: u32,
    /// Smoothing 0..=0.95; higher is calmer.
    pub smoothing: f64,
    pub accent: String,
    pub fps_cap: u32,
    pub sleep_after_seconds: u32,
    #[serde(default)]
    pub audio_opt_in: bool,
    /// Separate opt-in for microphone input; output opt-in
    /// never implies it.
    #[serde(default)]
    pub microphone_opt_in: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EffectState {
    Active,
    Sleeping,
    Static,
    Off,
}

impl AudioReactive {
    /// Pure power decision, same order as the shader wallpaper:
    /// off conditions, reduced motion, idle sleep, then active.
    pub fn state(
        &self,
        idle_seconds: u32,
        gaming: bool,
        locked: bool,
        reduced_motion: bool,
    ) -> EffectState {
        if locked || gaming {
            return EffectState::Off;
        }
        if reduced_motion {
            return EffectState::Static;
        }
        if idle_seconds >= self.sleep_after_seconds {
            return EffectState::Sleeping;
        }
        EffectState::Active
    }

    pub fn effective_fps(
        &self,
        idle_seconds: u32,
        gaming: bool,
        locked: bool,
        reduced_motion: bool,
    ) -> u32 {
        match self.state(idle_seconds, gaming, locked, reduced_motion) {
            EffectState::Active => self.fps_cap,
            _ => 0,
        }
    }
}

/// Deterministic bar heights for a level 0..=1: a fixed
/// centre-weighted profile, so editor preview, export and
/// tests agree without any audio hardware.
pub fn audio_bars(level: f64, bands: u32) -> Vec<f64> {
    let level = if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bands = bands.clamp(1, 64);
    (0..bands)
        .map(|i| {
            let x = if bands == 1 {
                0.0
            } else {
                (i as f64 / (bands - 1) as f64) * 2.0 - 1.0
            };
            let profile = 1.0 - 0.55 * x * x;
            (level * profile).clamp(0.0, 1.0)
        })
        .collect()
}

/// Elastic drag physics: surfaces stretch while dragged and
/// spring back on release. Reduced motion disables the stretch
/// entirely; the drag itself stays 1:1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElasticDrag {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Spring stiffness 20..=400 (higher = snappier).
    pub stiffness: f64,
    /// Damping ratio 0.2..=1.5; 1.0 = critically damped.
    pub damping: f64,
    /// Maximum visual stretch in px, however far you drag.
    pub max_stretch_px: f64,
    /// Drag resistance 0..=0.9: fraction of overshoot absorbed.
    pub resistance: f64,
    #[serde(default = "default_true")]
    pub respect_reduced_motion: bool,
}

impl ElasticDrag {
    /// Visual offset for a drag overshoot: resisted and capped,
    /// so a surface can never stretch without bound. Reduced
    /// motion (when respected) means no stretch at all.
    pub fn stretch(&self, overshoot_px: f64, reduced_motion: bool) -> f64 {
        if !self.enabled || (reduced_motion && self.respect_reduced_motion) {
            return 0.0;
        }
        if !overshoot_px.is_finite() {
            return 0.0;
        }
        let resisted = overshoot_px * (1.0 - self.resistance);
        resisted.clamp(-self.max_stretch_px, self.max_stretch_px)
    }

    /// One spring step towards rest (offset 0) for the release
    /// animation. Pure and deterministic; the host integrates
    /// it per frame and stops at rest (0 frames afterwards).
    pub fn spring_step(&self, offset: f64, velocity: f64, dt_seconds: f64) -> (f64, f64) {
        if !offset.is_finite() || !velocity.is_finite() || !dt_seconds.is_finite() {
            return (0.0, 0.0);
        }
        let dt = dt_seconds.clamp(0.0, 0.05);
        let damping_coeff = 2.0 * self.damping * self.stiffness.sqrt();
        let accel = -self.stiffness * offset - damping_coeff * velocity;
        let velocity = velocity + accel * dt;
        let offset = offset + velocity * dt;
        if offset.abs() < 0.05 && velocity.abs() < 0.5 {
            (0.0, 0.0)
        } else {
            (offset, velocity)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LottieTrigger {
    Hover,
    Click,
    Loop,
    State,
}

/// Lottie motion widget: an asset referenced by plain name,
/// supplied by the user with its own licence. Studio never
/// embeds, fetches or executes the animation file; the export
/// names it and caps its declared size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LottieWidget {
    pub id: String,
    pub label: String,
    /// Plain asset file name, e.g. `pulse.json`. No paths, no
    /// URLs, no traversal.
    pub asset_name: String,
    pub declared_bytes: u64,
    pub trigger: LottieTrigger,
    /// Playback speed 0.25..=2.0.
    pub speed: f64,
    /// Loop playback must still sleep; cap on loop seconds
    /// before it rests on the last frame (0 only for non-loop).
    pub loop_rest_after_seconds: u32,
    #[serde(default = "default_true")]
    pub static_on_reduced_motion: bool,
}

impl LottieWidget {
    /// Frame progress 0..=1 for an elapsed time, honouring
    /// reduced motion (static first frame) and the loop rest
    /// budget (rests on the last frame, 0 fps afterwards).
    pub fn progress(
        &self,
        elapsed_seconds: f64,
        duration_seconds: f64,
        reduced_motion: bool,
    ) -> f64 {
        if reduced_motion && self.static_on_reduced_motion {
            return 0.0;
        }
        if !elapsed_seconds.is_finite() || !duration_seconds.is_finite() || duration_seconds <= 0.0
        {
            return 0.0;
        }
        let t = elapsed_seconds.max(0.0) * self.speed;
        match self.trigger {
            LottieTrigger::Loop => {
                if elapsed_seconds >= self.loop_rest_after_seconds as f64 {
                    1.0
                } else {
                    (t / duration_seconds).fract()
                }
            }
            _ => (t / duration_seconds).clamp(0.0, 1.0),
        }
    }
}

/// The whole companion/effects layer of a rice (Milestone Z).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionLayer {
    pub deck: CompanionDeck,
    #[serde(default)]
    pub audio: Vec<AudioReactive>,
    pub elastic: ElasticDrag,
    #[serde(default)]
    pub lottie: Vec<LottieWidget>,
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

fn is_plain_asset_name(value: &str) -> bool {
    value.len() >= 6
        && value.len() <= 96
        && value.ends_with(".json")
        && !value.contains('/')
        && !value.contains('\\')
        && !value.contains("..")
        && !value.contains("://")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn err(errors: &mut Vec<ValidationError>, path: String, message: &str) {
    errors.push(ValidationError::new(path, message.to_string()));
}

impl CompanionLayer {
    pub fn validate(&self) -> Vec<ValidationError> {
        self.validate_at("companion")
    }

    pub(crate) fn validate_at(&self, prefix: &str) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let at = |p: &str| format!("{prefix}.{p}");

        let deck = &self.deck;
        if deck.idle_after_seconds == 0 || deck.idle_after_seconds > EFFECT_SLEEP_MAX_SECONDS {
            err(&mut errors, at("deck.idleAfterSeconds"), "must be 1..=3600");
        }
        if deck.pages.len() > MAX_DECK_PAGES {
            err(&mut errors, at("deck.pages"), "at most 16 pages");
        }
        let mut page_ids = Vec::new();
        let mut contexts = Vec::new();
        for (i, page) in deck.pages.iter().enumerate() {
            let p = format!("{prefix}.deck.pages[{i}]");
            if !is_id(&page.id) || page_ids.contains(&page.id) {
                err(&mut errors, format!("{p}.id"), "unique slug id required");
            }
            page_ids.push(page.id.clone());
            if contexts.contains(&page.context) {
                err(
                    &mut errors,
                    format!("{p}.context"),
                    "one page per context; priority must stay unambiguous",
                );
            }
            contexts.push(page.context);
            if !is_safe_text(&page.label, 64) || page.label.trim().is_empty() {
                err(&mut errors, format!("{p}.label"), "required bounded label");
            }
            if !(1..=8).contains(&page.columns) {
                err(&mut errors, format!("{p}.columns"), "must be 1..=8");
            }
            if page.tiles.len() > MAX_DECK_TILES_PER_PAGE {
                err(
                    &mut errors,
                    format!("{p}.tiles"),
                    "at most 48 tiles per page",
                );
            }
            let mut tile_ids = Vec::new();
            for (j, tile) in page.tiles.iter().enumerate() {
                let tp = format!("{p}.tiles[{j}]");
                if !is_id(&tile.id) || tile_ids.contains(&tile.id) {
                    err(&mut errors, format!("{tp}.id"), "unique slug id required");
                }
                tile_ids.push(tile.id.clone());
                if !is_safe_text(&tile.label, 64) || tile.label.trim().is_empty() {
                    err(&mut errors, format!("{tp}.label"), "required bounded label");
                }
                if !is_safe_text(&tile.glyph, 32) {
                    err(&mut errors, format!("{tp}.glyph"), "bounded glyph name");
                }
                if !is_hex_color(&tile.accent) {
                    err(&mut errors, format!("{tp}.accent"), "must be a hex colour");
                }
                if let Some(action) = &tile.action_id {
                    if !is_id(action) {
                        err(
                            &mut errors,
                            format!("{tp}.actionId"),
                            "registered action id only, never a command, URL or path",
                        );
                    }
                }
                if tile.state_kind != TileStateKind::None && tile.state_key.is_none() {
                    err(
                        &mut errors,
                        format!("{tp}.stateKey"),
                        "state display needs a push-value key",
                    );
                }
                if let Some(key) = &tile.state_key {
                    if !is_id(key) {
                        err(&mut errors, format!("{tp}.stateKey"), "must be a slug key");
                    }
                }
                if page.context == DeckContext::Lock && tile.action_id.is_some() {
                    err(
                        &mut errors,
                        format!("{tp}.actionId"),
                        "lock page is display-only; no actions on a locked PC",
                    );
                }
            }
        }

        if self.audio.len() > MAX_AUDIO_WIDGETS {
            err(&mut errors, at("audio"), "at most 16 audio widgets");
        }
        let mut audio_ids = Vec::new();
        for (i, a) in self.audio.iter().enumerate() {
            let p = format!("{prefix}.audio[{i}]");
            if !is_id(&a.id) || audio_ids.contains(&a.id) {
                err(&mut errors, format!("{p}.id"), "unique slug id required");
            }
            audio_ids.push(a.id.clone());
            if !(1..=64).contains(&a.bands) {
                err(&mut errors, format!("{p}.bands"), "must be 1..=64");
            }
            if !(0.0..=0.95).contains(&a.smoothing) {
                err(&mut errors, format!("{p}.smoothing"), "must be 0..=0.95");
            }
            if !is_hex_color(&a.accent) {
                err(&mut errors, format!("{p}.accent"), "must be a hex colour");
            }
            if a.fps_cap == 0 || a.fps_cap > EFFECT_FPS_MAX {
                err(&mut errors, format!("{p}.fpsCap"), "must be 1..=60");
            }
            if a.sleep_after_seconds == 0 || a.sleep_after_seconds > EFFECT_SLEEP_MAX_SECONDS {
                err(
                    &mut errors,
                    format!("{p}.sleepAfterSeconds"),
                    "must sleep after idle (1..=3600 s); 0 fps at rest",
                );
            }
            if !a.audio_opt_in {
                err(
                    &mut errors,
                    format!("{p}.audioOptIn"),
                    "audio reaction requires explicit opt-in",
                );
            }
            if a.source == AudioSource::Input && !a.microphone_opt_in {
                err(
                    &mut errors,
                    format!("{p}.microphoneOptIn"),
                    "microphone input requires its own separate opt-in",
                );
            }
        }

        let e = &self.elastic;
        if !(20.0..=400.0).contains(&e.stiffness) {
            err(&mut errors, at("elastic.stiffness"), "must be 20..=400");
        }
        if !(0.2..=1.5).contains(&e.damping) {
            err(&mut errors, at("elastic.damping"), "must be 0.2..=1.5");
        }
        if !(0.0..=120.0).contains(&e.max_stretch_px) {
            err(
                &mut errors,
                at("elastic.maxStretchPx"),
                "must be 0..=120 px; stretch is bounded",
            );
        }
        if !(0.0..=0.9).contains(&e.resistance) {
            err(&mut errors, at("elastic.resistance"), "must be 0..=0.9");
        }

        if self.lottie.len() > MAX_LOTTIE_WIDGETS {
            err(&mut errors, at("lottie"), "at most 32 lottie widgets");
        }
        let mut lottie_ids = Vec::new();
        for (i, l) in self.lottie.iter().enumerate() {
            let p = format!("{prefix}.lottie[{i}]");
            if !is_id(&l.id) || lottie_ids.contains(&l.id) {
                err(&mut errors, format!("{p}.id"), "unique slug id required");
            }
            lottie_ids.push(l.id.clone());
            if !is_safe_text(&l.label, 64) || l.label.trim().is_empty() {
                err(&mut errors, format!("{p}.label"), "required bounded label");
            }
            if !is_plain_asset_name(&l.asset_name) {
                err(
                    &mut errors,
                    format!("{p}.assetName"),
                    "plain .json file name only, never a path or URL",
                );
            }
            if l.declared_bytes == 0 || l.declared_bytes > LOTTIE_MAX_BYTES {
                err(
                    &mut errors,
                    format!("{p}.declaredBytes"),
                    "declared size must be 1..=2 MiB",
                );
            }
            if !(0.25..=2.0).contains(&l.speed) {
                err(&mut errors, format!("{p}.speed"), "must be 0.25..=2.0");
            }
            if l.trigger == LottieTrigger::Loop
                && (l.loop_rest_after_seconds == 0
                    || l.loop_rest_after_seconds > EFFECT_SLEEP_MAX_SECONDS)
            {
                err(
                    &mut errors,
                    format!("{p}.loopRestAfterSeconds"),
                    "looping lottie must rest after 1..=3600 s; 0 fps at rest",
                );
            }
        }
        errors
    }
}

/// Default companion layer: phone deck with normal / meeting /
/// agent / lock pages, one output-level audio bars widget,
/// elastic drag, one hover Lottie widget.
pub fn default_companion_layer() -> CompanionLayer {
    let tile = |id: &str,
                label: &str,
                glyph: &str,
                accent: &str,
                action: Option<&str>,
                state: TileStateKind,
                key: Option<&str>| DeckTile {
        id: id.into(),
        label: label.into(),
        glyph: glyph.into(),
        accent: accent.into(),
        action_id: action.map(|a| a.to_string()),
        state_kind: state,
        state_key: key.map(|k| k.to_string()),
        requires_confirm: false,
    };
    CompanionLayer {
        deck: CompanionDeck {
            enabled: true,
            device: DeckDevice::Phone,
            idle_after_seconds: 300,
            pages: vec![
                CompanionPage {
                    id: "home".into(),
                    label: "Home".into(),
                    context: DeckContext::Normal,
                    columns: 3,
                    tiles: vec![
                        tile(
                            "play",
                            "Play/Pause",
                            "play",
                            "#a78bfa",
                            Some("media-play-pause"),
                            TileStateKind::Toggle,
                            Some("media-playing"),
                        ),
                        tile(
                            "volume",
                            "Volume",
                            "volume",
                            "#22d3ee",
                            Some("volume-set"),
                            TileStateKind::Slider,
                            Some("volume"),
                        ),
                        tile(
                            "lock",
                            "Lock PC",
                            "lock",
                            "#fb923c",
                            Some("session-lock"),
                            TileStateKind::None,
                            None,
                        ),
                    ],
                },
                CompanionPage {
                    id: "meeting".into(),
                    label: "Meeting".into(),
                    context: DeckContext::Meeting,
                    columns: 2,
                    tiles: vec![
                        tile(
                            "mute",
                            "Mute mic",
                            "mic-off",
                            "#f87171",
                            Some("mic-mute-toggle"),
                            TileStateKind::Toggle,
                            Some("mic-muted"),
                        ),
                        tile(
                            "camera",
                            "Camera",
                            "camera",
                            "#4ade80",
                            Some("camera-toggle"),
                            TileStateKind::Toggle,
                            Some("camera-on"),
                        ),
                    ],
                },
                CompanionPage {
                    id: "agent".into(),
                    label: "Agent".into(),
                    context: DeckContext::Agent,
                    columns: 2,
                    tiles: vec![
                        tile(
                            "agent-state",
                            "Agent",
                            "bot",
                            "#a78bfa",
                            None,
                            TileStateKind::Text,
                            Some("agent-state"),
                        ),
                        tile(
                            "approve",
                            "Approve",
                            "check",
                            "#4ade80",
                            Some("agent-approve"),
                            TileStateKind::None,
                            None,
                        ),
                    ],
                },
                CompanionPage {
                    id: "locked".into(),
                    label: "Locked".into(),
                    context: DeckContext::Lock,
                    columns: 1,
                    tiles: vec![tile(
                        "clock",
                        "Clock",
                        "clock",
                        "#94a3b8",
                        None,
                        TileStateKind::Text,
                        Some("clock"),
                    )],
                },
            ],
        },
        audio: vec![AudioReactive {
            id: "desk-bars".into(),
            visual: AudioVisual::Bars,
            source: AudioSource::Output,
            bands: 24,
            smoothing: 0.6,
            accent: "#a78bfa".into(),
            fps_cap: 30,
            sleep_after_seconds: 60,
            audio_opt_in: true,
            microphone_opt_in: false,
        }],
        elastic: ElasticDrag {
            enabled: true,
            stiffness: 170.0,
            damping: 0.85,
            max_stretch_px: 48.0,
            resistance: 0.55,
            respect_reduced_motion: true,
        },
        lottie: vec![LottieWidget {
            id: "pulse".into(),
            label: "Pulse".into(),
            asset_name: "pulse.json".into(),
            declared_bytes: 48_000,
            trigger: LottieTrigger::Hover,
            speed: 1.0,
            loop_rest_after_seconds: 0,
            static_on_reduced_motion: true,
        }],
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionExportFile {
    pub path: String,
    pub contents: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionExport {
    pub files: Vec<CompanionExportFile>,
    pub warnings: Vec<String>,
}

/// Deterministic export: deck JSON, effects JSON and a README
/// naming every boundary. Pure data out; no server is started,
/// nothing is applied, no asset is embedded or fetched.
pub fn plan_companion_export(
    layer: &CompanionLayer,
) -> Result<CompanionExport, Vec<ValidationError>> {
    let errors = layer.validate();
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut warnings = vec![
        "deck export only: Studio runs no LAN server and opens no listener; pairing and transport belong to the companion runtime (Z1 Dekko/PhoneBox path or a future approved Z2)".to_string(),
        "tiles carry registered action ids and typed state keys only; commands and tokens never leave the PC".to_string(),
        "audio widgets read level only and sleep to 0 fps at idle, on lock and in gaming mode".to_string(),
        "lottie assets are referenced by name and supplied by the user with their own licence; nothing is embedded or fetched".to_string(),
    ];
    if layer.audio.iter().any(|a| a.source == AudioSource::Input) {
        warnings.push(
            "microphone input widget present: level only, separate opt-in recorded in the export"
                .to_string(),
        );
    }

    let deck_json = serde_json::to_string_pretty(&serde_json::json!({
        "format": "scarlix.companion-deck",
        "version": "1.0.0",
        "deck": layer.deck,
    }))
    .expect("companion deck serializes");
    let effects_json = serde_json::to_string_pretty(&serde_json::json!({
        "format": "scarlix.effects",
        "version": "1.0.0",
        "audio": layer.audio,
        "elastic": layer.elastic,
        "lottie": layer.lottie,
    }))
    .expect("companion effects serialize");

    let readme = format!(
        "# Companion deck + effects export (Milestone Z)\n\n\
         - `companion/deck.json` — {} pages (normal/idle/gaming/agent/\n  meeting/lock contexts), action ids and state keys only.\n\
         - `companion/effects.json` — {} audio widgets, elastic drag,\n  {} lottie widgets (assets by name, user-supplied).\n\n\
         Studio starts no server and applies nothing. Pairing,\n\
         transport and revocation belong to the companion runtime;\n\
         live behaviour with a real phone/tablet is a hardware\n\
         gate, not claimed by this export.\n",
        layer.deck.pages.len(),
        layer.audio.len(),
        layer.lottie.len(),
    );

    Ok(CompanionExport {
        files: vec![
            CompanionExportFile {
                path: "companion/deck.json".into(),
                contents: format!("{deck_json}\n"),
            },
            CompanionExportFile {
                path: "companion/effects.json".into(),
                contents: format!("{effects_json}\n"),
            },
            CompanionExportFile {
                path: "companion/README.md".into(),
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
        assert!(default_companion_layer().validate().is_empty());
    }

    #[test]
    fn lock_page_always_wins() {
        let layer = default_companion_layer();
        let page = layer
            .deck
            .page_for_context(true, true, true, true, 9999)
            .unwrap();
        assert_eq!(page.context, DeckContext::Lock);
        let page = layer
            .deck
            .page_for_context(false, true, true, false, 0)
            .unwrap();
        assert_eq!(page.context, DeckContext::Meeting);
        let page = layer
            .deck
            .page_for_context(false, false, false, false, 0)
            .unwrap();
        assert_eq!(page.context, DeckContext::Normal);
        // Idle with no idle page falls back to normal, never up.
        let page = layer
            .deck
            .page_for_context(false, false, false, false, 9999)
            .unwrap();
        assert_eq!(page.context, DeckContext::Normal);
    }

    #[test]
    fn lock_page_actions_and_payloads_are_rejected() {
        let mut layer = default_companion_layer();
        layer.deck.pages[3].tiles[0].action_id = Some("session-unlock".into());
        assert!(!layer.validate().is_empty());
        let mut layer = default_companion_layer();
        layer.deck.pages[0].tiles[0].action_id = Some("rm -rf /".into());
        assert!(!layer.validate().is_empty());
        let mut layer = default_companion_layer();
        layer.deck.pages[0].tiles[0].action_id = Some("https://evil.example".into());
        assert!(!layer.validate().is_empty());
    }

    #[test]
    fn audio_needs_opt_ins_and_sleeps() {
        let mut layer = default_companion_layer();
        layer.audio[0].audio_opt_in = false;
        assert!(!layer.validate().is_empty());
        let mut layer = default_companion_layer();
        layer.audio[0].source = AudioSource::Input;
        assert!(!layer.validate().is_empty(), "mic needs its own opt-in");
        layer.audio[0].microphone_opt_in = true;
        assert!(layer.validate().is_empty());
        let a = &default_companion_layer().audio[0];
        assert_eq!(a.effective_fps(0, false, false, false), 30);
        assert_eq!(a.effective_fps(60, false, false, false), 0);
        assert_eq!(a.state(0, true, false, false), EffectState::Off);
        assert_eq!(a.state(0, false, true, false), EffectState::Off);
        assert_eq!(a.state(0, false, false, true), EffectState::Static);
    }

    #[test]
    fn audio_bars_are_deterministic_and_bounded() {
        let bars = audio_bars(1.0, 24);
        assert_eq!(bars.len(), 24);
        assert!(bars.iter().all(|b| (0.0..=1.0).contains(b)));
        assert!(bars[12] > bars[0], "centre-weighted");
        assert_eq!(audio_bars(f64::NAN, 8), vec![0.0; 8]);
        assert_eq!(audio_bars(2.0, 1), vec![1.0]);
    }

    #[test]
    fn elastic_stretch_is_capped_and_spring_rests() {
        let layer = default_companion_layer();
        let e = &layer.elastic;
        assert_eq!(e.stretch(10_000.0, false), 48.0);
        assert_eq!(e.stretch(-10_000.0, false), -48.0);
        assert_eq!(e.stretch(100.0, true), 0.0, "reduced motion: no stretch");
        let (mut offset, mut velocity) = (48.0, 0.0);
        for _ in 0..600 {
            let next = e.spring_step(offset, velocity, 1.0 / 60.0);
            offset = next.0;
            velocity = next.1;
            if offset == 0.0 && velocity == 0.0 {
                break;
            }
        }
        assert_eq!((offset, velocity), (0.0, 0.0), "spring comes to rest");
    }

    #[test]
    fn lottie_asset_rules_and_rest() {
        let mut layer = default_companion_layer();
        layer.lottie[0].asset_name = "../secret.json".into();
        assert!(!layer.validate().is_empty());
        let mut layer = default_companion_layer();
        layer.lottie[0].asset_name = "https://example.com/a.json".into();
        assert!(!layer.validate().is_empty());
        let mut layer = default_companion_layer();
        layer.lottie[0].declared_bytes = LOTTIE_MAX_BYTES + 1;
        assert!(!layer.validate().is_empty());
        let mut layer = default_companion_layer();
        layer.lottie[0].trigger = LottieTrigger::Loop;
        assert!(!layer.validate().is_empty(), "loop must rest");
        layer.lottie[0].loop_rest_after_seconds = 30;
        assert!(layer.validate().is_empty());
        let l = &layer.lottie[0];
        assert_eq!(l.progress(5.0, 2.0, true), 0.0, "reduced motion static");
        assert_eq!(l.progress(31.0, 2.0, false), 1.0, "loop rests");
    }

    #[test]
    fn export_is_deterministic_and_serverless() {
        let layer = default_companion_layer();
        let a = plan_companion_export(&layer).unwrap();
        let b = plan_companion_export(&layer).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.files.len(), 3);
        assert!(a.warnings.iter().any(|w| w.contains("no LAN server")));
        assert!(a.files[0].contents.contains("scarlix.companion-deck"));
        assert!(!a.files[0].contents.contains("://"));
    }
}
