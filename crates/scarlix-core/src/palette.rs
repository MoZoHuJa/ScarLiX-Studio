//! Theme Engine runtime palette generation (Milestone J1/J3).
//!
//! Own implementation, no copied code or assets and no new
//! dependency: dominant colors are extracted with a 4-bit-per-channel
//! histogram, and a full 12-color token set is derived in HSL space
//! with contrast checks. Non-color tokens (typography, shape,
//! spacing, effects) are preserved from the base token set, so a
//! generated palette restyles colors atomically without touching the
//! rest of the theme.
//!
//! Image decoding is deliberately bounded and honest about its
//! limits:
//!
//! - PNG (non-interlaced; gray, RGB, palette, gray+alpha, RGBA;
//!   1/2/4/8/16-bit) decoded by hand using `flate2`.
//!   Interlaced (Adam7) PNGs are refused, not guessed.
//! - PPM (`P6` binary and `P3` ASCII) and BMP (uncompressed
//!   24/32-bit), decoded by hand.
//! - JPEG via `zune-jpeg` (MIT OR Apache-2.0 OR Zlib) and WebP
//!   (lossy, lossless and the first frame of animated files) via
//!   `image-webp` (MIT OR Apache-2.0), both pure Rust.
//!
//! Every format is capped by file size and pixel count before a
//! full decode allocation. Nothing is downloaded and no external
//! wallpaper or asset is bundled: offline palettes below are seed
//! colors invented for Studio.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::storage::ProjectError;
use crate::theme::ThemeTokens;

/// Hard cap for a wallpaper file read for palette extraction.
pub const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u64 = 100_000_000;
const TARGET_SAMPLES: u64 = 65_536;

/// Light or dark specialisation of a whole token set (J3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeVariant {
    Dark,
    Light,
}

impl ThemeVariant {
    pub fn as_str(&self) -> &'static str {
        match self {
            ThemeVariant::Dark => "dark",
            ThemeVariant::Light => "light",
        }
    }

    pub fn parse(text: &str) -> Result<Self, ProjectError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "dark" => Ok(ThemeVariant::Dark),
            "light" => Ok(ThemeVariant::Light),
            other => Err(ProjectError::new(
                "PALETTE_VARIANT_INVALID",
                format!("unknown theme variant {other:?} (expected \"dark\" or \"light\")"),
            )),
        }
    }
}

/// Named palette generation modes (J1). Names are Studio's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaletteMode {
    /// Calm dark theme from the seed hues.
    Midnight,
    /// Bright light theme from the seed hues.
    Daylight,
    /// Saturated dark theme; accents carry the wallpaper energy.
    Vivid,
    /// Desaturated dark theme for quiet desktops.
    Velvet,
    /// Desaturated light theme, paper-like surfaces.
    Porcelain,
}

impl PaletteMode {
    pub fn id(&self) -> &'static str {
        match self {
            PaletteMode::Midnight => "midnight",
            PaletteMode::Daylight => "daylight",
            PaletteMode::Vivid => "vivid",
            PaletteMode::Velvet => "velvet",
            PaletteMode::Porcelain => "porcelain",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            PaletteMode::Midnight => "Midnight",
            PaletteMode::Daylight => "Daylight",
            PaletteMode::Vivid => "Vivid",
            PaletteMode::Velvet => "Velvet",
            PaletteMode::Porcelain => "Porcelain",
        }
    }

    pub fn variant(&self) -> ThemeVariant {
        match self {
            PaletteMode::Midnight | PaletteMode::Vivid | PaletteMode::Velvet => ThemeVariant::Dark,
            PaletteMode::Daylight | PaletteMode::Porcelain => ThemeVariant::Light,
        }
    }

    pub fn parse(text: &str) -> Result<Self, ProjectError> {
        match text.trim().to_ascii_lowercase().as_str() {
            "midnight" => Ok(PaletteMode::Midnight),
            "daylight" => Ok(PaletteMode::Daylight),
            "vivid" => Ok(PaletteMode::Vivid),
            "velvet" => Ok(PaletteMode::Velvet),
            "porcelain" => Ok(PaletteMode::Porcelain),
            other => Err(ProjectError::new(
                "PALETTE_MODE_INVALID",
                format!(
                    "unknown palette mode {other:?} (expected midnight, daylight, vivid, velvet or porcelain)"
                ),
            )),
        }
    }

    fn params(&self) -> ModeParams {
        match self {
            PaletteMode::Midnight => ModeParams {
                saturation_scale: 1.0,
                saturation_cap: 0.80,
                surface_saturation: 0.30,
                accent_lightness_dark: 0.68,
                accent_lightness_light: 0.42,
            },
            PaletteMode::Daylight => ModeParams {
                saturation_scale: 1.0,
                saturation_cap: 0.78,
                surface_saturation: 0.20,
                accent_lightness_dark: 0.68,
                accent_lightness_light: 0.42,
            },
            PaletteMode::Vivid => ModeParams {
                saturation_scale: 1.35,
                saturation_cap: 0.95,
                surface_saturation: 0.42,
                accent_lightness_dark: 0.62,
                accent_lightness_light: 0.40,
            },
            PaletteMode::Velvet => ModeParams {
                saturation_scale: 0.55,
                saturation_cap: 0.55,
                surface_saturation: 0.18,
                accent_lightness_dark: 0.70,
                accent_lightness_light: 0.44,
            },
            PaletteMode::Porcelain => ModeParams {
                saturation_scale: 0.60,
                saturation_cap: 0.52,
                surface_saturation: 0.12,
                accent_lightness_dark: 0.70,
                accent_lightness_light: 0.44,
            },
        }
    }
}

struct ModeParams {
    saturation_scale: f64,
    saturation_cap: f64,
    surface_saturation: f64,
    accent_lightness_dark: f64,
    accent_lightness_light: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteModeInfo {
    pub id: String,
    pub label: String,
    pub variant: ThemeVariant,
    pub description: String,
}

/// All generation modes, for the UI (single source of truth).
pub fn palette_modes() -> Vec<PaletteModeInfo> {
    [
        (PaletteMode::Midnight, "Calm dark theme from the seed hues."),
        (
            PaletteMode::Daylight,
            "Bright light theme from the seed hues.",
        ),
        (
            PaletteMode::Vivid,
            "Saturated dark theme; the accents carry the wallpaper energy.",
        ),
        (PaletteMode::Velvet, "Muted dark theme for a quiet desktop."),
        (
            PaletteMode::Porcelain,
            "Muted light theme with paper-like surfaces.",
        ),
    ]
    .into_iter()
    .map(|(mode, description)| PaletteModeInfo {
        id: mode.id().to_string(),
        label: mode.label().to_string(),
        variant: mode.variant(),
        description: description.to_string(),
    })
    .collect()
}

/// One dominant/seed color and its share of the sampled image
/// (0.0..=1.0; equal shares for hand-entered seeds).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedColor {
    pub hex: String,
    pub share: f64,
}

/// A built-in offline palette: invented seed colors, no assets, no
/// network. Generating from it works fully offline.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflinePalette {
    pub id: String,
    pub name: String,
    pub description: String,
    pub seed_colors: Vec<String>,
}

pub fn offline_palettes() -> Vec<OfflinePalette> {
    let raw: [(&str, &str, &str, [&str; 4]); 6] = [
        (
            "violet-night",
            "Violet Night",
            "Violet and teal over deep blue.",
            ["#7C6CFF", "#39C2C9", "#F2B263", "#1B2138"],
        ),
        (
            "forest-mist",
            "Forest Mist",
            "Moss greens with a warm glint.",
            ["#4FAE7A", "#9CCB86", "#E3C878", "#16241D"],
        ),
        (
            "ember-dusk",
            "Ember Dusk",
            "Ember orange cooling into plum.",
            ["#E06C4F", "#E9A13B", "#8E5EA2", "#2A1B22"],
        ),
        (
            "ocean-glass",
            "Ocean Glass",
            "Sea blue, glass teal, pale sand.",
            ["#2E7FC2", "#35B6AC", "#F2D492", "#10222E"],
        ),
        (
            "rose-porcelain",
            "Rose Porcelain",
            "Rose and sage on warm porcelain.",
            ["#C65D7B", "#7FA6A3", "#E8B4A0", "#F6ECE8"],
        ),
        (
            "sandstone",
            "Sandstone",
            "Clay, olive and slate on sand.",
            ["#B7793C", "#7D8C5C", "#4F7A8A", "#EFE3D0"],
        ),
    ];
    raw.into_iter()
        .map(|(id, name, description, seeds)| OfflinePalette {
            id: id.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            seed_colors: seeds.iter().map(|s| s.to_string()).collect(),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContrastCheck {
    pub pair: String,
    pub ratio: f64,
    /// WCAG AA for normal text (ratio >= 4.5).
    pub passes_aa: bool,
}

/// Result of one palette generation: the derived token set plus the
/// evidence (seeds, contrast) the UI shows before the user applies.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedPalette {
    pub mode: String,
    pub mode_label: String,
    pub variant: ThemeVariant,
    /// Where the seeds came from, e.g. `image:png 3840x2160`,
    /// `offline:violet-night` or `seed-colors`.
    pub source: String,
    pub seed_colors: Vec<SeedColor>,
    pub tokens: ThemeTokens,
    pub contrast: Vec<ContrastCheck>,
    pub notes: Vec<String>,
}

/// Dominant colors extracted from one image.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagePalette {
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub sampled_pixels: u64,
    pub seed_colors: Vec<SeedColor>,
}

/// Dark and light specialisations of one token set (J3). The variant
/// the tokens already are is kept verbatim; the other is derived
/// atomically from its accent hues.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantPair {
    pub dark: ThemeTokens,
    pub light: ThemeTokens,
    pub source_variant: ThemeVariant,
}

// --- Color math (own implementation) ---

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rgb {
    r: u8,
    g: u8,
    b: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Hsl {
    /// Degrees, 0..360.
    h: f64,
    /// 0..=1.
    s: f64,
    /// 0..=1.
    l: f64,
}

/// Parse `#RGB`, `#RRGGBB` or `RRGGBB` (case-insensitive).
pub fn parse_hex_color(text: &str) -> Option<String> {
    let rgb = parse_hex(text)?;
    Some(to_hex(rgb))
}

fn parse_hex(text: &str) -> Option<Rgb> {
    let hex = text.trim().strip_prefix('#').unwrap_or(text.trim());
    let digit = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let bytes = hex.as_bytes();
    match bytes.len() {
        3 => Some(Rgb {
            r: digit(bytes[0])? * 17,
            g: digit(bytes[1])? * 17,
            b: digit(bytes[2])? * 17,
        }),
        6 => Some(Rgb {
            r: digit(bytes[0])? * 16 + digit(bytes[1])?,
            g: digit(bytes[2])? * 16 + digit(bytes[3])?,
            b: digit(bytes[4])? * 16 + digit(bytes[5])?,
        }),
        _ => None,
    }
}

fn to_hex(rgb: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b)
}

fn rgb_to_hsl(rgb: Rgb) -> Hsl {
    let r = f64::from(rgb.r) / 255.0;
    let g = f64::from(rgb.g) / 255.0;
    let b = f64::from(rgb.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f64::EPSILON {
        return Hsl { h: 0.0, s: 0.0, l };
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < f64::EPSILON {
        60.0 * (((g - b) / d) % 6.0)
    } else if (max - g).abs() < f64::EPSILON {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    Hsl {
        h: h.rem_euclid(360.0),
        s: s.clamp(0.0, 1.0),
        l: l.clamp(0.0, 1.0),
    }
}

fn hsl_to_rgb(hsl: Hsl) -> Rgb {
    let h = hsl.h.rem_euclid(360.0);
    let s = hsl.s.clamp(0.0, 1.0);
    let l = hsl.l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let channel = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb {
        r: channel(r),
        g: channel(g),
        b: channel(b),
    }
}

fn hsl_hex(h: f64, s: f64, l: f64) -> String {
    to_hex(hsl_to_rgb(Hsl { h, s, l }))
}

fn relative_luminance(rgb: Rgb) -> f64 {
    let linear = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
}

/// WCAG contrast ratio between two hex colors (1.0..=21.0).
pub fn contrast_ratio(a: &str, b: &str) -> Option<f64> {
    let la = relative_luminance(parse_hex(a)?);
    let lb = relative_luminance(parse_hex(b)?);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    Some((hi + 0.05) / (lo + 0.05))
}

fn hue_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).abs().rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Which variant a token set currently is, from its background.
pub fn tokens_variant(tokens: &ThemeTokens) -> ThemeVariant {
    match tokens.colors.get("background").and_then(|c| parse_hex(c)) {
        Some(rgb) if relative_luminance(rgb) > 0.18 => ThemeVariant::Light,
        _ => ThemeVariant::Dark,
    }
}

/// Move `fg` lightness away from `bg` until the contrast target is
/// met (bounded; returns the best effort).
fn ensure_contrast(mut fg: Hsl, bg_hex: &str, target: f64, lighten: bool) -> Hsl {
    for _ in 0..60 {
        let ratio = contrast_ratio(&to_hex(hsl_to_rgb(fg)), bg_hex).unwrap_or(1.0);
        if ratio >= target {
            break;
        }
        fg.l = if lighten {
            (fg.l + 0.01).min(0.99)
        } else {
            (fg.l - 0.01).max(0.01)
        };
    }
    fg
}

// --- Palette generation ---

struct SeedHsl {
    hsl: Hsl,
    share: f64,
}

fn seed_score(seed: &SeedHsl) -> f64 {
    // A small vivid accent in a mostly gray wallpaper should still
    // drive the theme, so saturation weighs more than raw share.
    seed.hsl.s.powf(1.2) * (0.25 + seed.share.max(0.0).sqrt())
}

fn pick_seed<'a>(
    seeds: &'a [SeedHsl],
    avoid_hues: &[f64],
    min_distance: f64,
) -> Option<&'a SeedHsl> {
    seeds
        .iter()
        .filter(|seed| seed.hsl.s > 0.08)
        .filter(|seed| {
            avoid_hues
                .iter()
                .all(|h| hue_distance(seed.hsl.h, *h) >= min_distance)
        })
        .max_by(|a, b| {
            seed_score(a)
                .partial_cmp(&seed_score(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
}

/// Generate a full token set from seed colors in the given mode.
/// Deterministic: same base + seeds + mode, same tokens.
pub fn generate_palette(
    base: &ThemeTokens,
    seeds: &[SeedColor],
    mode: PaletteMode,
    source: &str,
) -> Result<GeneratedPalette, ProjectError> {
    generate_palette_inner(base, seeds, mode, source, false)
}

/// `ordered_roles`: seeds are already role-ordered
/// (primary, secondary, accent) — offline palettes and dark/light
/// specialisation — so hues keep their roles instead of being
/// re-ranked by saturation score.
fn generate_palette_inner(
    base: &ThemeTokens,
    seeds: &[SeedColor],
    mode: PaletteMode,
    source: &str,
    ordered_roles: bool,
) -> Result<GeneratedPalette, ProjectError> {
    if seeds.is_empty() {
        return Err(ProjectError::new(
            "PALETTE_NO_SEEDS",
            "at least one seed color is required to generate a palette",
        ));
    }
    let mut seed_hsl = Vec::new();
    let mut normalized = Vec::new();
    for seed in seeds {
        let rgb = parse_hex(&seed.hex).ok_or_else(|| {
            ProjectError::new(
                "PALETTE_SEED_INVALID",
                format!("seed color {:?} is not a hex color", seed.hex),
            )
        })?;
        // Shares from callers/image decoders are sanitized: finite
        // and within 0..=1 (audit S4).
        let share = if seed.share.is_finite() {
            seed.share.clamp(0.0, 1.0)
        } else {
            0.0
        };
        seed_hsl.push(SeedHsl {
            hsl: rgb_to_hsl(rgb),
            share,
        });
        normalized.push(SeedColor {
            hex: to_hex(rgb),
            share: (share * 10_000.0).round() / 10_000.0,
        });
    }

    let params = mode.params();
    let variant = mode.variant();
    let dark = variant == ThemeVariant::Dark;

    // Accent hues: primary from the strongest saturated seed,
    // secondary/accent from distinct hues when the image offers
    // them, otherwise derived by rotation (documented in notes).
    let mut notes = Vec::new();
    let ordered = |index: usize| -> Option<&SeedHsl> {
        if ordered_roles {
            seed_hsl.get(index).filter(|seed| seed.hsl.s > 0.08)
        } else {
            None
        }
    };
    let primary_seed = ordered(0).or_else(|| pick_seed(&seed_hsl, &[], 0.0));
    let (primary_hue, primary_sat) = match primary_seed {
        Some(seed) => (seed.hsl.h, seed.hsl.s),
        None => {
            notes.push(
                "Seeds carry almost no saturation; a violet accent hue was derived instead."
                    .to_string(),
            );
            (258.0, 0.55)
        }
    };
    let secondary_seed = ordered(1).or_else(|| pick_seed(&seed_hsl, &[primary_hue], 45.0));
    let (secondary_hue, secondary_sat) = match secondary_seed {
        Some(seed) => (seed.hsl.h, seed.hsl.s),
        None => {
            notes.push(
                "No second distinct hue in the seeds; secondary was derived by rotating the primary hue."
                    .to_string(),
            );
            ((primary_hue + 150.0) % 360.0, primary_sat)
        }
    };
    let accent_seed =
        ordered(2).or_else(|| pick_seed(&seed_hsl, &[primary_hue, secondary_hue], 30.0));
    let (accent_hue, accent_sat) = match accent_seed {
        Some(seed) => (seed.hsl.h, seed.hsl.s),
        None => {
            notes.push(
                "No third distinct hue in the seeds; accent was derived from the primary hue."
                    .to_string(),
            );
            ((primary_hue + 38.0) % 360.0, primary_sat)
        }
    };

    let accent_sat_scaled =
        |sat: f64| (sat * params.saturation_scale).clamp(0.22, params.saturation_cap);
    let surface_sat = (primary_sat * params.surface_saturation).clamp(0.04, 0.34);
    let accent_l = if dark {
        params.accent_lightness_dark
    } else {
        params.accent_lightness_light
    };

    let (background, surface, surface_elevated, border, text, text_muted) = if dark {
        (
            hsl_hex(primary_hue, surface_sat, 0.075),
            hsl_hex(primary_hue, surface_sat * 0.92, 0.115),
            hsl_hex(primary_hue, surface_sat * 0.85, 0.165),
            hsl_hex(primary_hue, surface_sat * 0.80, 0.26),
            hsl_hex(primary_hue, surface_sat * 0.35, 0.95),
            hsl_hex(primary_hue, surface_sat * 0.55, 0.74),
        )
    } else {
        (
            hsl_hex(primary_hue, surface_sat, 0.945),
            hsl_hex(primary_hue, surface_sat * 0.70, 0.985),
            hsl_hex(primary_hue, surface_sat * 0.45, 0.995),
            hsl_hex(primary_hue, surface_sat * 0.90, 0.80),
            hsl_hex(primary_hue, surface_sat * 0.80, 0.14),
            hsl_hex(primary_hue, surface_sat * 0.70, 0.40),
        )
    };

    // Contrast-guarantee the text and accent roles against the
    // background (lighten on dark, darken on light).
    let fix = |h: f64, s: f64, l: f64, target: f64| -> String {
        let hsl = ensure_contrast(Hsl { h, s, l }, &background, target, dark);
        to_hex(hsl_to_rgb(hsl))
    };
    let text = {
        let hsl = rgb_to_hsl(parse_hex(&text).expect("generated hex parses"));
        to_hex(hsl_to_rgb(ensure_contrast(hsl, &background, 7.0, dark)))
    };
    let text_muted = {
        let hsl = rgb_to_hsl(parse_hex(&text_muted).expect("generated hex parses"));
        to_hex(hsl_to_rgb(ensure_contrast(hsl, &background, 4.5, dark)))
    };

    let semantic_sat = accent_sat_scaled(0.55);
    let semantic_l = if dark { 0.64 } else { 0.36 };
    let mut colors = BTreeMap::new();
    colors.insert("background".to_string(), background.clone());
    colors.insert("surface".to_string(), surface);
    colors.insert("surfaceElevated".to_string(), surface_elevated);
    colors.insert(
        "primary".to_string(),
        fix(primary_hue, accent_sat_scaled(primary_sat), accent_l, 3.5),
    );
    colors.insert(
        "secondary".to_string(),
        fix(
            secondary_hue,
            accent_sat_scaled(secondary_sat),
            accent_l,
            3.5,
        ),
    );
    colors.insert(
        "accent".to_string(),
        fix(accent_hue, accent_sat_scaled(accent_sat), accent_l, 3.5),
    );
    colors.insert("text".to_string(), text);
    colors.insert("textMuted".to_string(), text_muted);
    colors.insert("border".to_string(), border);
    colors.insert(
        "success".to_string(),
        fix(145.0, semantic_sat, semantic_l, 3.5),
    );
    colors.insert(
        "warning".to_string(),
        fix(42.0, semantic_sat, semantic_l, 3.5),
    );
    colors.insert(
        "danger".to_string(),
        fix(352.0, semantic_sat, semantic_l, 3.5),
    );

    let tokens = ThemeTokens {
        schema_version: base.schema_version.clone(),
        colors,
        typography: base.typography.clone(),
        shape: base.shape.clone(),
        spacing: base.spacing.clone(),
        effects: base.effects.clone(),
    };
    let issues = tokens.validate();
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }

    let contrast = [
        ("text/background", "text"),
        ("textMuted/background", "textMuted"),
        ("primary/background", "primary"),
        ("secondary/background", "secondary"),
        ("accent/background", "accent"),
    ]
    .into_iter()
    .map(|(pair, token)| {
        let ratio = contrast_ratio(&tokens.colors[token], &background).unwrap_or(1.0);
        ContrastCheck {
            pair: pair.to_string(),
            ratio: (ratio * 100.0).round() / 100.0,
            passes_aa: ratio >= 4.5,
        }
    })
    .collect();

    Ok(GeneratedPalette {
        mode: mode.id().to_string(),
        mode_label: mode.label().to_string(),
        variant,
        source: source.to_string(),
        seed_colors: normalized,
        tokens,
        contrast,
        notes,
    })
}

/// Generate from hand-entered dominant colors (equal shares).
pub fn generate_from_seed_colors(
    base: &ThemeTokens,
    hex_colors: &[String],
    mode: PaletteMode,
) -> Result<GeneratedPalette, ProjectError> {
    let share = if hex_colors.is_empty() {
        0.0
    } else {
        1.0 / hex_colors.len() as f64
    };
    let seeds: Vec<SeedColor> = hex_colors
        .iter()
        .map(|hex| SeedColor {
            hex: hex.clone(),
            share,
        })
        .collect();
    generate_palette(base, &seeds, mode, "seed-colors")
}

/// Generate from a built-in offline palette by id.
pub fn generate_from_offline(
    base: &ThemeTokens,
    palette_id: &str,
    mode: PaletteMode,
) -> Result<GeneratedPalette, ProjectError> {
    let palette = offline_palettes()
        .into_iter()
        .find(|p| p.id == palette_id)
        .ok_or_else(|| {
            ProjectError::new(
                "PALETTE_OFFLINE_UNKNOWN",
                format!("unknown offline palette {palette_id:?}"),
            )
        })?;
    let share = 1.0 / palette.seed_colors.len() as f64;
    let seeds: Vec<SeedColor> = palette
        .seed_colors
        .iter()
        .map(|hex| SeedColor {
            hex: hex.clone(),
            share,
        })
        .collect();
    generate_palette_inner(base, &seeds, mode, &format!("offline:{}", palette.id), true)
}

/// Generate from wallpaper image bytes (PNG/PPM/BMP/JPEG/WebP;
/// see module docs for the honest format limits).
pub fn generate_from_image_bytes(
    base: &ThemeTokens,
    bytes: &[u8],
    mode: PaletteMode,
) -> Result<GeneratedPalette, ProjectError> {
    let image = extract_image_palette(bytes)?;
    let source = format!("image:{} {}x{}", image.format, image.width, image.height);
    let mut generated = generate_palette(base, &image.seed_colors, mode, &source)?;
    generated.notes.push(format!(
        "Sampled {} pixels from the {} image; the image itself is not copied into the project.",
        image.sampled_pixels, image.format
    ));
    Ok(generated)
}

/// Generate from a wallpaper file the user chose. Read-only; the
/// file is never modified or copied.
pub fn generate_from_image_file(
    base: &ThemeTokens,
    path: &Path,
    mode: PaletteMode,
) -> Result<GeneratedPalette, ProjectError> {
    let metadata = std::fs::metadata(path).map_err(|e| {
        ProjectError::new(
            "PALETTE_IMAGE_UNREADABLE",
            format!("reading {}: {e}", path.display()),
        )
    })?;
    if !metadata.is_file() {
        return Err(ProjectError::new(
            "PALETTE_IMAGE_UNREADABLE",
            format!("{} is not a file", path.display()),
        ));
    }
    if metadata.len() > MAX_IMAGE_BYTES as u64 {
        return Err(ProjectError::new(
            "PALETTE_IMAGE_TOO_LARGE",
            format!(
                "{} is {} bytes; the palette extractor accepts at most {} bytes",
                path.display(),
                metadata.len(),
                MAX_IMAGE_BYTES
            ),
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| {
        ProjectError::new(
            "PALETTE_IMAGE_UNREADABLE",
            format!("reading {}: {e}", path.display()),
        )
    })?;
    generate_from_image_bytes(base, &bytes, mode)
}

/// Atomically specialise a whole token set to `target` (J3): every
/// color is re-derived from the current accent hues in one step;
/// non-color tokens are preserved. Already being the target variant
/// is a no-op returning the tokens verbatim, so toggling in the UI
/// never silently rewrites a hand-tuned set.
pub fn specialize_tokens(
    tokens: &ThemeTokens,
    target: ThemeVariant,
) -> Result<ThemeTokens, ProjectError> {
    if tokens_variant(tokens) == target {
        return Ok(tokens.clone());
    }
    let seeds: Vec<SeedColor> = ["primary", "secondary", "accent"]
        .into_iter()
        .filter_map(|name| tokens.colors.get(name))
        .map(|hex| SeedColor {
            hex: hex.clone(),
            share: 1.0 / 3.0,
        })
        .collect();
    let mode = match target {
        ThemeVariant::Dark => PaletteMode::Midnight,
        ThemeVariant::Light => PaletteMode::Daylight,
    };
    Ok(generate_palette_inner(tokens, &seeds, mode, "specialize", true)?.tokens)
}

/// Both variants of a token set: the current one verbatim, the
/// other derived. Used by the Noctalia `both` palette export and
/// the UI dark/light split preview.
pub fn variant_pair(tokens: &ThemeTokens) -> Result<VariantPair, ProjectError> {
    Ok(VariantPair {
        dark: specialize_tokens(tokens, ThemeVariant::Dark)?,
        light: specialize_tokens(tokens, ThemeVariant::Light)?,
        source_variant: tokens_variant(tokens),
    })
}

// --- Dominant color extraction ---

#[derive(Default, Clone, Copy)]
struct Bucket {
    count: u64,
    sum_r: u64,
    sum_g: u64,
    sum_b: u64,
}

struct Histogram {
    buckets: Vec<Bucket>,
    sampled: u64,
}

impl Histogram {
    fn new() -> Self {
        Histogram {
            buckets: vec![Bucket::default(); 4096],
            sampled: 0,
        }
    }

    fn add(&mut self, r: u8, g: u8, b: u8, a: u8) {
        if a < 128 {
            return;
        }
        let index =
            ((usize::from(r) >> 4) << 8) | ((usize::from(g) >> 4) << 4) | (usize::from(b) >> 4);
        let bucket = &mut self.buckets[index];
        bucket.count += 1;
        bucket.sum_r += u64::from(r);
        bucket.sum_g += u64::from(g);
        bucket.sum_b += u64::from(b);
        self.sampled += 1;
    }

    fn dominant(&self, limit: usize) -> Vec<SeedColor> {
        let mut candidates: Vec<(u64, Rgb)> = self
            .buckets
            .iter()
            .filter(|b| b.count > 0)
            .map(|b| {
                (
                    b.count,
                    Rgb {
                        r: (b.sum_r / b.count) as u8,
                        g: (b.sum_g / b.count) as u8,
                        b: (b.sum_b / b.count) as u8,
                    },
                )
            })
            .collect();
        // Deterministic: count descending, then color ascending.
        candidates.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(a.1.r.cmp(&b.1.r))
                .then(a.1.g.cmp(&b.1.g))
                .then(a.1.b.cmp(&b.1.b))
        });
        let distance2 = |a: Rgb, b: Rgb| {
            let dr = i32::from(a.r) - i32::from(b.r);
            let dg = i32::from(a.g) - i32::from(b.g);
            let db = i32::from(a.b) - i32::from(b.b);
            dr * dr + dg * dg + db * db
        };
        let mut chosen: Vec<(u64, Rgb)> = Vec::new();
        for min_distance in [42 * 42, 20 * 20, 0] {
            for candidate in &candidates {
                if chosen.len() >= limit {
                    break;
                }
                if chosen.iter().any(|(_, rgb)| rgb == &candidate.1) {
                    continue;
                }
                if chosen
                    .iter()
                    .all(|(_, rgb)| distance2(*rgb, candidate.1) >= min_distance)
                {
                    chosen.push(*candidate);
                }
            }
            if chosen.len() >= 3 || chosen.len() >= limit {
                break;
            }
        }
        // Shares are cluster shares: every sampled bucket counts
        // toward its nearest chosen color, so shares sum to 1
        // instead of reporting single histogram buckets.
        let mut cluster_counts = vec![0u64; chosen.len()];
        for (count, rgb) in &candidates {
            if let Some((index, _)) = chosen
                .iter()
                .enumerate()
                .min_by_key(|(_, (_, chosen_rgb))| distance2(*chosen_rgb, *rgb))
            {
                cluster_counts[index] += count;
            }
        }
        let mut seeds: Vec<SeedColor> = chosen
            .into_iter()
            .zip(cluster_counts)
            .map(|((_, rgb), count)| SeedColor {
                hex: to_hex(rgb),
                share: if self.sampled == 0 {
                    0.0
                } else {
                    ((count as f64 / self.sampled as f64) * 10_000.0).round() / 10_000.0
                },
            })
            .collect();
        seeds.sort_by(|a, b| {
            b.share
                .partial_cmp(&a.share)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.hex.cmp(&b.hex))
        });
        seeds
    }
}

fn sample_stride(total_pixels: u64) -> u64 {
    total_pixels.div_ceil(TARGET_SAMPLES).max(1)
}

fn image_error(code: &'static str, message: impl Into<String>) -> ProjectError {
    ProjectError::new(code, message)
}

/// Extract dominant colors from image bytes. See module docs for
/// supported formats and limits.
pub fn extract_image_palette(bytes: &[u8]) -> Result<ImagePalette, ProjectError> {
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(image_error(
            "PALETTE_IMAGE_TOO_LARGE",
            format!(
                "image is {} bytes; the palette extractor accepts at most {} bytes",
                bytes.len(),
                MAX_IMAGE_BYTES
            ),
        ));
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        decode_png(bytes)
    } else if bytes.starts_with(b"BM") {
        decode_bmp(bytes)
    } else if bytes.starts_with(b"P6") || bytes.starts_with(b"P3") {
        decode_ppm(bytes)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        decode_jpeg(bytes)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        decode_webp(bytes)
    } else {
        Err(image_error(
            "PALETTE_IMAGE_UNSUPPORTED",
            "unrecognized image format; PNG, PPM, BMP, JPEG and WebP wallpapers are supported, or enter dominant colors manually",
        ))
    }
}

fn sample_rgb_pixels(
    format: &str,
    width: u32,
    height: u32,
    pixels: &[u8],
    channels: usize,
) -> Result<ImagePalette, ProjectError> {
    let total = check_dimensions(width, height)?;
    let expected = (total as usize)
        .checked_mul(channels)
        .ok_or_else(|| image_error("PALETTE_IMAGE_INVALID", "decoded image size overflow"))?;
    if pixels.len() != expected {
        return Err(image_error(
            "PALETTE_IMAGE_INVALID",
            format!(
                "decoded {format} has {} bytes, expected {expected}",
                pixels.len()
            ),
        ));
    }
    let stride = sample_stride(total);
    let mut histogram = Histogram::new();
    for (index, pixel) in pixels.chunks_exact(channels).enumerate() {
        if !(index as u64).is_multiple_of(stride) {
            continue;
        }
        let alpha = if channels == 4 { pixel[3] } else { 255 };
        histogram.add(pixel[0], pixel[1], pixel[2], alpha);
    }
    finish_image(format, width, height, &histogram)
}

fn decode_jpeg(bytes: &[u8]) -> Result<ImagePalette, ProjectError> {
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    use zune_jpeg::JpegDecoder;

    let options = DecoderOptions::default()
        .set_max_width(16_384)
        .set_max_height(16_384)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(
        zune_jpeg::zune_core::bytestream::ZCursor::new(bytes),
        options,
    );
    decoder.decode_headers().map_err(|e| {
        image_error(
            "PALETTE_IMAGE_INVALID",
            format!("invalid JPEG wallpaper: {e}"),
        )
    })?;
    let info = decoder
        .info()
        .ok_or_else(|| image_error("PALETTE_IMAGE_INVALID", "JPEG headers carry no image info"))?;
    let (width, height) = (u32::from(info.width), u32::from(info.height));
    check_dimensions(width, height)?;
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| image_error("PALETTE_IMAGE_INVALID", "JPEG output size overflow"))?;
    let expected = (u64::from(width) * u64::from(height) * 3) as usize;
    if size != expected {
        return Err(image_error(
            "PALETTE_IMAGE_INVALID",
            "JPEG decoder output geometry mismatch",
        ));
    }
    let mut pixels = vec![0u8; size];
    decoder.decode_into(&mut pixels).map_err(|e| {
        image_error(
            "PALETTE_IMAGE_INVALID",
            format!("invalid JPEG wallpaper: {e}"),
        )
    })?;
    sample_rgb_pixels("jpeg", width, height, &pixels, 3)
}

fn decode_webp(bytes: &[u8]) -> Result<ImagePalette, ProjectError> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| {
        image_error(
            "PALETTE_IMAGE_INVALID",
            format!("invalid WebP wallpaper: {e}"),
        )
    })?;
    let (width, height) = decoder.dimensions();
    check_dimensions(width, height)?;
    // Bound decoder allocations to the decoded frame plus slack
    // for its internal working buffers.
    let frame_bytes = (u64::from(width) * u64::from(height) * 4) as usize;
    decoder.set_memory_limit(frame_bytes.saturating_mul(4).max(1 << 20));
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| image_error("PALETTE_IMAGE_INVALID", "WebP output size overflow"))?;
    let channels = if decoder.has_alpha() { 4 } else { 3 };
    let mut pixels = vec![0u8; size];
    decoder.read_image(&mut pixels).map_err(|e| {
        image_error(
            "PALETTE_IMAGE_INVALID",
            format!("invalid WebP wallpaper: {e}"),
        )
    })?;
    sample_rgb_pixels("webp", width, height, &pixels, channels)
}

fn finish_image(
    format: &str,
    width: u32,
    height: u32,
    histogram: &Histogram,
) -> Result<ImagePalette, ProjectError> {
    if histogram.sampled == 0 {
        return Err(image_error(
            "PALETTE_IMAGE_EMPTY",
            "the image has no opaque pixels to sample",
        ));
    }
    Ok(ImagePalette {
        format: format.to_string(),
        width,
        height,
        sampled_pixels: histogram.sampled,
        seed_colors: histogram.dominant(8),
    })
}

fn check_dimensions(width: u32, height: u32) -> Result<u64, ProjectError> {
    let pixels = u64::from(width) * u64::from(height);
    if width == 0 || height == 0 || pixels > MAX_IMAGE_PIXELS {
        return Err(image_error(
            "PALETTE_IMAGE_INVALID",
            format!("unsupported image dimensions {width}x{height}"),
        ));
    }
    Ok(pixels)
}

// PNG: own minimal decoder (non-interlaced). Chunk CRCs are not
// verified; the zlib stream checksum covers the pixel data.
fn decode_png(bytes: &[u8]) -> Result<ImagePalette, ProjectError> {
    let invalid = |message: &str| image_error("PALETTE_IMAGE_INVALID", message.to_string());
    let mut offset = 8usize;
    let mut header: Option<(u32, u32, u8, u8, u8)> = None; // w,h,depth,type,interlace
    let mut palette: Vec<Rgb> = Vec::new();
    let mut palette_alpha: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    while offset + 8 <= bytes.len() {
        let length = u32::from_be_bytes(
            bytes[offset..offset + 4]
                .try_into()
                .map_err(|_| invalid("truncated PNG chunk"))?,
        ) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(length)
            .filter(|end| *end + 4 <= bytes.len())
            .ok_or_else(|| invalid("truncated PNG chunk data"))?;
        let data = &bytes[data_start..data_end];
        match kind {
            b"IHDR" => {
                if data.len() != 13 {
                    return Err(invalid("invalid PNG IHDR"));
                }
                header = Some((
                    u32::from_be_bytes(data[0..4].try_into().unwrap()),
                    u32::from_be_bytes(data[4..8].try_into().unwrap()),
                    data[8],
                    data[9],
                    data[12],
                ));
                if data[10] != 0 || data[11] != 0 {
                    return Err(invalid("unsupported PNG compression/filter method"));
                }
            }
            b"PLTE" => {
                palette = data
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|c| Rgb {
                        r: c[0],
                        g: c[1],
                        b: c[2],
                    })
                    .collect();
            }
            b"tRNS" => palette_alpha = data.to_vec(),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        offset = data_end + 4;
    }
    let (width, height, bit_depth, color_type, interlace) =
        header.ok_or_else(|| invalid("PNG has no IHDR"))?;
    if interlace != 0 {
        return Err(image_error(
            "PALETTE_IMAGE_UNSUPPORTED",
            "interlaced (Adam7) PNG wallpapers are not decoded; re-export the image as a non-interlaced PNG, or enter its dominant colors manually",
        ));
    }
    let channels: usize = match color_type {
        0 => 1, // gray
        2 => 3, // RGB
        3 => 1, // palette index
        4 => 2, // gray + alpha
        6 => 4, // RGBA
        other => return Err(invalid(&format!("unsupported PNG color type {other}"))),
    };
    let depth_ok = match color_type {
        0 => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
        3 => matches!(bit_depth, 1 | 2 | 4 | 8),
        _ => matches!(bit_depth, 8 | 16),
    };
    if !depth_ok {
        return Err(invalid(&format!(
            "unsupported PNG bit depth {bit_depth} for color type {color_type}"
        )));
    }
    if color_type == 3 && palette.is_empty() {
        return Err(invalid("palette PNG has no PLTE chunk"));
    }
    let total = check_dimensions(width, height)?;
    let stride = sample_stride(total);
    let bits_per_pixel = channels * usize::from(bit_depth);
    let row_bytes = (usize::try_from(width).unwrap_or(0) * bits_per_pixel).div_ceil(8);
    let filter_bpp = bits_per_pixel.div_ceil(8).max(1);

    let mut decoder = flate2::read::ZlibDecoder::new(&idat[..]);
    let mut histogram = Histogram::new();
    let mut previous = vec![0u8; row_bytes];
    let mut pixel_index: u64 = 0;
    for _row in 0..height {
        let mut filter = [0u8; 1];
        decoder
            .read_exact(&mut filter)
            .map_err(|_| invalid("truncated PNG pixel data"))?;
        let mut row = vec![0u8; row_bytes];
        decoder
            .read_exact(&mut row)
            .map_err(|_| invalid("truncated PNG pixel data"))?;
        unfilter_png_row(filter[0], &mut row, &previous, filter_bpp)
            .ok_or_else(|| invalid("invalid PNG row filter"))?;
        for x in 0..width {
            if pixel_index.is_multiple_of(stride) {
                let (r, g, b, a) = png_pixel(
                    &row,
                    x,
                    channels,
                    bit_depth,
                    color_type,
                    &palette,
                    &palette_alpha,
                );
                histogram.add(r, g, b, a);
            }
            pixel_index += 1;
        }
        previous = row;
    }
    finish_image("png", width, height, &histogram)
}

fn unfilter_png_row(filter: u8, row: &mut [u8], previous: &[u8], bpp: usize) -> Option<()> {
    match filter {
        0 => {}
        1 => {
            for i in bpp..row.len() {
                row[i] = row[i].wrapping_add(row[i - bpp]);
            }
        }
        2 => {
            for i in 0..row.len() {
                row[i] = row[i].wrapping_add(previous[i]);
            }
        }
        3 => {
            for i in 0..row.len() {
                let left = if i >= bpp { u16::from(row[i - bpp]) } else { 0 };
                let up = u16::from(previous[i]);
                row[i] = row[i].wrapping_add(((left + up) / 2) as u8);
            }
        }
        4 => {
            for i in 0..row.len() {
                let a = if i >= bpp { i32::from(row[i - bpp]) } else { 0 };
                let b = i32::from(previous[i]);
                let c = if i >= bpp {
                    i32::from(previous[i - bpp])
                } else {
                    0
                };
                let p = a + b - c;
                let pa = (p - a).abs();
                let pb = (p - b).abs();
                let pc = (p - c).abs();
                let predictor = if pa <= pb && pa <= pc {
                    a
                } else if pb <= pc {
                    b
                } else {
                    c
                };
                row[i] = row[i].wrapping_add(predictor as u8);
            }
        }
        _ => return None,
    }
    Some(())
}

fn png_sample(row: &[u8], bit_offset: usize, bit_depth: u8) -> u32 {
    match bit_depth {
        16 => {
            let byte = bit_offset / 8;
            u32::from(row.get(byte).copied().unwrap_or(0)) * 256
                + u32::from(row.get(byte + 1).copied().unwrap_or(0))
        }
        8 => u32::from(row.get(bit_offset / 8).copied().unwrap_or(0)),
        depth => {
            let byte = row.get(bit_offset / 8).copied().unwrap_or(0);
            let shift = 8 - depth - (bit_offset % 8) as u8;
            u32::from((byte >> shift) & ((1u16 << depth) - 1) as u8)
        }
    }
}

fn png_pixel(
    row: &[u8],
    x: u32,
    channels: usize,
    bit_depth: u8,
    color_type: u8,
    palette: &[Rgb],
    palette_alpha: &[u8],
) -> (u8, u8, u8, u8) {
    let max = (1u32 << bit_depth) - 1;
    let scale = |value: u32| -> u8 { (value * 255).checked_div(max).unwrap_or(0) as u8 };
    let base = x as usize * channels * usize::from(bit_depth);
    let sample =
        |channel: usize| png_sample(row, base + channel * usize::from(bit_depth), bit_depth);
    match color_type {
        0 => {
            let gray = scale(sample(0));
            (gray, gray, gray, 255)
        }
        2 => (scale(sample(0)), scale(sample(1)), scale(sample(2)), 255),
        3 => {
            let index = sample(0) as usize;
            let rgb = palette
                .get(index)
                .copied()
                .unwrap_or(Rgb { r: 0, g: 0, b: 0 });
            let alpha = palette_alpha.get(index).copied().unwrap_or(255);
            (rgb.r, rgb.g, rgb.b, alpha)
        }
        4 => {
            let gray = scale(sample(0));
            (gray, gray, gray, scale(sample(1)))
        }
        _ => (
            scale(sample(0)),
            scale(sample(1)),
            scale(sample(2)),
            scale(sample(3)),
        ),
    }
}

// BMP: uncompressed 24/32-bit only.
fn decode_bmp(bytes: &[u8]) -> Result<ImagePalette, ProjectError> {
    let invalid = |message: &str| image_error("PALETTE_IMAGE_INVALID", message.to_string());
    if bytes.len() < 54 {
        return Err(invalid("truncated BMP header"));
    }
    let data_offset = u32::from_le_bytes(bytes[10..14].try_into().unwrap()) as usize;
    let dib_size = u32::from_le_bytes(bytes[14..18].try_into().unwrap());
    if dib_size < 40 {
        return Err(image_error(
            "PALETTE_IMAGE_UNSUPPORTED",
            "only BMP files with a BITMAPINFOHEADER or newer are decoded",
        ));
    }
    let width_signed = i32::from_le_bytes(bytes[18..22].try_into().unwrap());
    let height_signed = i32::from_le_bytes(bytes[22..26].try_into().unwrap());
    let planes = u16::from_le_bytes(bytes[26..28].try_into().unwrap());
    let bpp = u16::from_le_bytes(bytes[28..30].try_into().unwrap());
    let compression = u32::from_le_bytes(bytes[30..34].try_into().unwrap());
    if planes != 1 || width_signed == 0 || height_signed == 0 {
        return Err(invalid("invalid BMP dimensions"));
    }
    if !matches!(bpp, 24 | 32) || compression != 0 {
        return Err(image_error(
            "PALETTE_IMAGE_UNSUPPORTED",
            format!(
                "only uncompressed 24/32-bit BMP wallpapers are decoded (this one is {bpp}-bit, compression {compression})"
            ),
        ));
    }
    let width = width_signed.unsigned_abs();
    let height = height_signed.unsigned_abs();
    let total = check_dimensions(width, height)?;
    let stride = sample_stride(total);
    let bytes_per_pixel = usize::from(bpp) / 8;
    let row_stride = (usize::from(bpp) * width as usize).div_ceil(32) * 4;
    let needed = data_offset
        .checked_add(row_stride * height as usize)
        .ok_or_else(|| invalid("BMP size overflow"))?;
    if needed > bytes.len() {
        return Err(invalid("truncated BMP pixel data"));
    }
    let top_down = height_signed < 0;
    let mut histogram = Histogram::new();
    let mut pixel_index: u64 = 0;
    for row in 0..height {
        let file_row = if top_down { row } else { height - 1 - row };
        let row_start = data_offset + file_row as usize * row_stride;
        for x in 0..width {
            if pixel_index.is_multiple_of(stride) {
                let start = row_start + x as usize * bytes_per_pixel;
                let (b, g, r) = (bytes[start], bytes[start + 1], bytes[start + 2]);
                let a = if bytes_per_pixel == 4 {
                    // Many 32-bit BMPs leave alpha zero; treat that
                    // as opaque instead of discarding the image.
                    let alpha = bytes[start + 3];
                    if alpha == 0 {
                        255
                    } else {
                        alpha
                    }
                } else {
                    255
                };
                histogram.add(r, g, b, a);
            }
            pixel_index += 1;
        }
    }
    finish_image("bmp", width, height, &histogram)
}

// PPM: P6 binary and P3 ASCII, maxval up to 65535.
fn decode_ppm(bytes: &[u8]) -> Result<ImagePalette, ProjectError> {
    let invalid = |message: &str| image_error("PALETTE_IMAGE_INVALID", message.to_string());
    let binary = bytes.starts_with(b"P6");
    let mut pos = 2usize;
    let next_token = |pos: &mut usize| -> Option<String> {
        loop {
            while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
                *pos += 1;
            }
            if *pos < bytes.len() && bytes[*pos] == b'#' {
                while *pos < bytes.len() && bytes[*pos] != b'\n' {
                    *pos += 1;
                }
                continue;
            }
            break;
        }
        let start = *pos;
        while *pos < bytes.len() && !bytes[*pos].is_ascii_whitespace() && bytes[*pos] != b'#' {
            *pos += 1;
        }
        if start == *pos {
            None
        } else {
            Some(String::from_utf8_lossy(&bytes[start..*pos]).into_owned())
        }
    };
    let parse_u32 = |token: Option<String>| -> Result<u32, ProjectError> {
        token
            .and_then(|t| t.parse::<u32>().ok())
            .ok_or_else(|| invalid("invalid PPM header"))
    };
    let width = parse_u32(next_token(&mut pos))?;
    let height = parse_u32(next_token(&mut pos))?;
    let maxval = parse_u32(next_token(&mut pos))?;
    if maxval == 0 || maxval > 65535 {
        return Err(invalid("unsupported PPM maxval"));
    }
    let total = check_dimensions(width, height)?;
    let stride = sample_stride(total);
    let scale = |value: u32| ((value.min(maxval) * 255) / maxval) as u8;
    let mut histogram = Histogram::new();
    if binary {
        // One whitespace byte separates header and raster.
        if pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let bytes_per_sample = if maxval > 255 { 2 } else { 1 };
        let needed = (total as usize)
            .checked_mul(3 * bytes_per_sample)
            .ok_or_else(|| invalid("PPM size overflow"))?;
        if pos + needed > bytes.len() {
            return Err(invalid("truncated PPM raster"));
        }
        for pixel in 0..total {
            if pixel % stride != 0 {
                continue;
            }
            let start = pos + pixel as usize * 3 * bytes_per_sample;
            let sample = |channel: usize| -> u32 {
                let at = start + channel * bytes_per_sample;
                if bytes_per_sample == 2 {
                    u32::from(bytes[at]) * 256 + u32::from(bytes[at + 1])
                } else {
                    u32::from(bytes[at])
                }
            };
            histogram.add(scale(sample(0)), scale(sample(1)), scale(sample(2)), 255);
        }
    } else {
        let mut pixel: u64 = 0;
        while pixel < total {
            let mut rgb = [0u8; 3];
            for channel in &mut rgb {
                let value = parse_u32(next_token(&mut pos))?;
                *channel = scale(value);
            }
            if pixel.is_multiple_of(stride) {
                histogram.add(rgb[0], rgb[1], rgb[2], 255);
            }
            pixel += 1;
        }
    }
    finish_image("ppm", width, height, &histogram)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn base_tokens() -> ThemeTokens {
        ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap()
    }

    fn seeds(hexes: &[&str]) -> Vec<SeedColor> {
        let share = 1.0 / hexes.len() as f64;
        hexes
            .iter()
            .map(|hex| SeedColor {
                hex: hex.to_string(),
                share,
            })
            .collect()
    }

    #[test]
    fn every_mode_generates_valid_tokens_with_contrast() {
        for mode in [
            PaletteMode::Midnight,
            PaletteMode::Daylight,
            PaletteMode::Vivid,
            PaletteMode::Velvet,
            PaletteMode::Porcelain,
        ] {
            let generated = generate_palette(
                &base_tokens(),
                &seeds(&["#3A6EA5", "#C96F4A", "#E8C872"]),
                mode,
                "test",
            )
            .unwrap();
            assert_eq!(generated.tokens.validate(), vec![], "mode {}", mode.id());
            assert_eq!(tokens_variant(&generated.tokens), mode.variant());
            // Non-color tokens preserved atomically.
            assert_eq!(generated.tokens.typography, base_tokens().typography);
            assert_eq!(generated.tokens.shape, base_tokens().shape);
            let text = generated
                .contrast
                .iter()
                .find(|c| c.pair == "text/background")
                .unwrap();
            assert!(
                text.ratio >= 7.0,
                "mode {} text ratio {}",
                mode.id(),
                text.ratio
            );
            assert!(text.passes_aa);
        }
    }

    #[test]
    fn generation_is_deterministic_and_offline_palettes_work() {
        let a =
            generate_from_offline(&base_tokens(), "forest-mist", PaletteMode::Midnight).unwrap();
        let b =
            generate_from_offline(&base_tokens(), "forest-mist", PaletteMode::Midnight).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.source, "offline:forest-mist");
        for palette in offline_palettes() {
            for mode in [PaletteMode::Midnight, PaletteMode::Daylight] {
                let generated = generate_from_offline(&base_tokens(), &palette.id, mode).unwrap();
                assert_eq!(generated.tokens.validate(), vec![]);
            }
        }
        assert_eq!(
            generate_from_offline(&base_tokens(), "nope", PaletteMode::Midnight)
                .unwrap_err()
                .code,
            "PALETTE_OFFLINE_UNKNOWN"
        );
    }

    #[test]
    fn gray_seeds_and_bad_seeds_are_handled_honestly() {
        let generated = generate_palette(
            &base_tokens(),
            &seeds(&["#808080", "#404040"]),
            PaletteMode::Midnight,
            "test",
        )
        .unwrap();
        assert!(generated.notes.iter().any(|n| n.contains("saturation")));
        assert_eq!(
            generate_from_seed_colors(
                &base_tokens(),
                &["purple".to_string()],
                PaletteMode::Midnight
            )
            .unwrap_err()
            .code,
            "PALETTE_SEED_INVALID"
        );
        assert_eq!(
            generate_from_seed_colors(&base_tokens(), &[], PaletteMode::Midnight)
                .unwrap_err()
                .code,
            "PALETTE_NO_SEEDS"
        );
    }

    #[test]
    fn specialize_is_atomic_and_idempotent() {
        let dark = base_tokens();
        assert_eq!(tokens_variant(&dark), ThemeVariant::Dark);
        // Same variant: verbatim, no silent rewrite.
        assert_eq!(specialize_tokens(&dark, ThemeVariant::Dark).unwrap(), dark);
        let light = specialize_tokens(&dark, ThemeVariant::Light).unwrap();
        assert_eq!(tokens_variant(&light), ThemeVariant::Light);
        assert_eq!(light.validate(), vec![]);
        // Every color changed (atomic whole-set specialisation),
        // non-color tokens untouched.
        for (name, value) in &light.colors {
            assert_ne!(value, &dark.colors[name], "color {name} unchanged");
        }
        assert_eq!(light.typography, dark.typography);
        assert_eq!(light.effects, dark.effects);
        // Accent roles keep their hues: secondary stays teal-ish,
        // accent stays warm (no saturation re-ranking).
        let hue = |tokens: &ThemeTokens, name: &str| {
            rgb_to_hsl(parse_hex(&tokens.colors[name]).unwrap()).h
        };
        assert!(hue_distance(hue(&light, "secondary"), hue(&dark, "secondary")) < 20.0);
        assert!(hue_distance(hue(&light, "accent"), hue(&dark, "accent")) < 20.0);
        assert!(hue_distance(hue(&light, "primary"), hue(&dark, "primary")) < 20.0);
        // Light back to dark, and the pair keeps the source verbatim.
        let pair = variant_pair(&dark).unwrap();
        assert_eq!(pair.dark, dark);
        assert_eq!(pair.light, light);
        assert_eq!(pair.source_variant, ThemeVariant::Dark);
        let pair_from_light = variant_pair(&light).unwrap();
        assert_eq!(pair_from_light.light, light);
        assert_eq!(tokens_variant(&pair_from_light.dark), ThemeVariant::Dark);
    }

    fn ppm_bytes(width: u32, height: u32, pixels: &[(u8, u8, u8)]) -> Vec<u8> {
        let mut bytes = format!("P6\n{width} {height}\n255\n").into_bytes();
        for (r, g, b) in pixels {
            bytes.extend_from_slice(&[*r, *g, *b]);
        }
        bytes
    }

    #[test]
    fn ppm_dominant_colors_and_generation() {
        // 3/4 deep blue, 1/4 warm orange.
        let mut pixels = vec![(20u8, 40u8, 120u8); 75];
        pixels.extend(vec![(230u8, 130u8, 40u8); 25]);
        let bytes = ppm_bytes(10, 10, &pixels);
        let image = extract_image_palette(&bytes).unwrap();
        assert_eq!(image.format, "ppm");
        assert_eq!(image.sampled_pixels, 100);
        assert_eq!(image.seed_colors[0].hex, "#142878");
        assert!((image.seed_colors[0].share - 0.75).abs() < 0.001);
        let total_share: f64 = image.seed_colors.iter().map(|s| s.share).sum();
        assert!((total_share - 1.0).abs() < 0.01, "shares sum {total_share}");
        let generated =
            generate_from_image_bytes(&base_tokens(), &bytes, PaletteMode::Midnight).unwrap();
        assert_eq!(generated.tokens.validate(), vec![]);
        assert!(generated.source.starts_with("image:ppm 10x10"));
    }

    fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        // CRC is not verified by the decoder; fixtures use zero.
        let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
        chunk.extend_from_slice(kind);
        chunk.extend_from_slice(data);
        chunk.extend_from_slice(&[0, 0, 0, 0]);
        chunk
    }

    fn png_bytes(
        width: u32,
        height: u32,
        color_type: u8,
        raw_rows: &[u8],
        palette: Option<&[u8]>,
        interlace: u8,
    ) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, color_type, 0, 0, interlace]);
        bytes.extend(png_chunk(b"IHDR", &ihdr));
        if let Some(palette) = palette {
            bytes.extend(png_chunk(b"PLTE", palette));
        }
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(raw_rows).unwrap();
        let compressed = encoder.finish().unwrap();
        bytes.extend(png_chunk(b"IDAT", &compressed));
        bytes.extend(png_chunk(b"IEND", &[]));
        bytes
    }

    #[test]
    fn png_rgb_and_palette_and_filters_decode() {
        // 2x2 RGB, filter 0 rows: red, green / blue, red.
        let raw = [
            0, 255, 0, 0, 0, 255, 0, //
            0, 0, 0, 255, 255, 0, 0,
        ];
        let image = extract_image_palette(&png_bytes(2, 2, 2, &raw, None, 0)).unwrap();
        assert_eq!(image.format, "png");
        assert_eq!(image.seed_colors[0].hex, "#FF0000");
        assert!((image.seed_colors[0].share - 0.5).abs() < 0.001);

        // Palette PNG: index 1 (teal) everywhere.
        let raw = [0, 1, 1, 0, 1, 1];
        let image =
            extract_image_palette(&png_bytes(2, 2, 3, &raw, Some(&[0, 0, 0, 0, 180, 180]), 0))
                .unwrap();
        assert_eq!(image.seed_colors[0].hex, "#00B4B4");

        // Sub filter (1): second pixel stored as delta from first.
        // Pixels (10,20,30) and (15,25,35): deltas (5,5,5).
        let raw = [1, 10, 20, 30, 5, 5, 5];
        let image = extract_image_palette(&png_bytes(2, 1, 2, &raw, None, 0)).unwrap();
        assert!(image.seed_colors.iter().any(|s| s.hex == "#0F1923"));
    }

    #[test]
    fn bmp_decodes_and_unsupported_formats_are_refused() {
        // 2x1 24-bit BMP, bottom-up single row: blue, orange (BGR).
        let mut bmp = vec![0u8; 54];
        bmp[0] = b'B';
        bmp[1] = b'M';
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&2i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&1i32.to_le_bytes());
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        bmp.extend_from_slice(&[200, 60, 20, 40, 140, 230, 0, 0]); // BGR + padding
        let image = extract_image_palette(&bmp).unwrap();
        assert_eq!(image.format, "bmp");
        assert_eq!(image.sampled_pixels, 2);
        assert!(image.seed_colors.iter().any(|s| s.hex == "#E68C28"));

        // Corrupt JPEG/WebP: refused as invalid, not unsupported.
        assert_eq!(
            extract_image_palette(&[0xFF, 0xD8, 0xFF, 0xE0])
                .unwrap_err()
                .code,
            "PALETTE_IMAGE_INVALID"
        );
        assert_eq!(
            extract_image_palette(b"RIFFxxxxWEBP").unwrap_err().code,
            "PALETTE_IMAGE_INVALID"
        );
        let raw = [0, 0, 0, 0];
        let err = extract_image_palette(&png_bytes(1, 1, 2, &raw, None, 1)).unwrap_err();
        assert_eq!(err.code, "PALETTE_IMAGE_UNSUPPORTED");
        assert!(err.message.contains("interlaced"));
        assert_eq!(
            extract_image_palette(b"not an image").unwrap_err().code,
            "PALETTE_IMAGE_UNSUPPORTED"
        );
    }

    #[test]
    fn jpeg_and_webp_decode_to_palette() {
        // Generated 16x16 samples: left half red, right half teal.
        let jpeg: &[u8] = &[
            255, 216, 255, 224, 0, 16, 74, 70, 73, 70, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 255, 219, 0,
            67, 0, 2, 1, 1, 1, 1, 1, 2, 1, 1, 1, 2, 2, 2, 2, 2, 4, 3, 2, 2, 2, 2, 5, 4, 4, 3, 4, 6,
            5, 6, 6, 6, 5, 6, 6, 6, 7, 9, 8, 6, 7, 9, 7, 6, 6, 8, 11, 8, 9, 10, 10, 10, 10, 10, 6,
            8, 11, 12, 11, 10, 12, 9, 10, 10, 10, 255, 219, 0, 67, 1, 2, 2, 2, 2, 2, 2, 5, 3, 3, 5,
            10, 7, 6, 7, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10,
            10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10,
            10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 255, 192, 0, 17, 8, 0, 16, 0, 16, 3, 1, 34,
            0, 2, 17, 1, 3, 17, 1, 255, 196, 0, 31, 0, 0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0,
            0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 255, 196, 0, 181, 16, 0, 2, 1, 3, 3, 2, 4, 3,
            5, 5, 4, 4, 0, 0, 1, 125, 1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6, 19, 81, 97, 7, 34,
            113, 20, 50, 129, 145, 161, 8, 35, 66, 177, 193, 21, 82, 209, 240, 36, 51, 98, 114,
            130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54, 55, 56, 57, 58, 67,
            68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103,
            104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 131, 132, 133, 134, 135, 136,
            137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167,
            168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198,
            199, 200, 201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 225, 226, 227, 228,
            229, 230, 231, 232, 233, 234, 241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 255,
            196, 0, 31, 1, 0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7,
            8, 9, 10, 11, 255, 196, 0, 181, 17, 0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119,
            0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50, 129, 8, 20, 66,
            145, 161, 177, 193, 9, 35, 51, 82, 240, 21, 98, 114, 209, 10, 22, 36, 52, 225, 37, 241,
            23, 24, 25, 26, 38, 39, 40, 41, 42, 53, 54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73,
            74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115, 116,
            117, 118, 119, 120, 121, 122, 130, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147,
            148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178,
            179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202,
            210, 211, 212, 213, 214, 215, 216, 217, 218, 226, 227, 228, 229, 230, 231, 232, 233,
            234, 242, 243, 244, 245, 246, 247, 248, 249, 250, 255, 218, 0, 12, 3, 1, 0, 2, 17, 3,
            17, 0, 63, 0, 249, 254, 189, 226, 188, 30, 189, 226, 184, 124, 6, 255, 0, 153, 143,
            253, 193, 255, 0, 220, 167, 103, 237, 81, 255, 0, 154, 67, 254, 234, 31, 251, 164, 127,
            255, 217,
        ];
        let image = extract_image_palette(jpeg).unwrap();
        assert_eq!(image.format, "jpeg");
        assert_eq!((image.width, image.height), (16, 16));
        assert_eq!(image.sampled_pixels, 256);
        assert!(image.seed_colors.iter().any(|c| c.share > 0.3));

        for webp in [
            &[
                82, 73, 70, 70, 42, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 76, 29, 0, 0, 0, 47, 15,
                192, 3, 0, 15, 112, 20, 198, 107, 152, 223, 195, 114, 254, 67, 11, 98, 193, 100,
                254, 210, 221, 25, 68, 244, 63, 116, 1, 0,
            ][..],
            &[
                82, 73, 70, 70, 66, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 32, 54, 0, 0, 0, 16, 2, 0,
                157, 1, 42, 16, 0, 16, 0, 0, 128, 8, 37, 160, 2, 116, 186, 1, 248, 1, 250, 0, 3,
                200, 0, 254, 241, 175, 255, 254, 24, 167, 255, 244, 1, 92, 140, 149, 191, 225, 77,
                127, 252, 88, 78, 34, 198, 220, 127, 247, 234, 224, 0,
            ][..],
        ] {
            let image = extract_image_palette(webp).unwrap();
            assert_eq!(image.format, "webp");
            assert_eq!((image.width, image.height), (16, 16));
            assert!(image.seed_colors.iter().any(|c| c.share > 0.3));
        }

        // Truncated samples are invalid, never a panic or guess.
        assert_eq!(
            extract_image_palette(&jpeg[..jpeg.len() / 2])
                .unwrap_err()
                .code,
            "PALETTE_IMAGE_INVALID"
        );
        let webp: &[u8] = &[
            82, 73, 70, 70, 42, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 76, 29, 0, 0, 0, 47, 15, 192,
            3, 0, 15, 112, 20, 198, 107, 152, 223, 195, 114, 254, 67, 11, 98, 193, 100, 254, 210,
            221, 25, 68, 244, 63, 116, 1, 0,
        ];
        assert!(extract_image_palette(&webp[..webp.len() - 5]).is_err());
    }
}
