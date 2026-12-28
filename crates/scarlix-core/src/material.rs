//! Glass material and motion tokens (Milestone T): how surfaces
//! look and move, as data the editor and adapters share.
//!
//! A `GlassMaterial` describes a translucent surface (opacity,
//! blur, tint, rim light, noise, glow, corner radius); `MotionTokens`
//! describe spring animation intent with explicit accessibility and
//! gaming fallbacks. Both are plain values with bounded ranges —
//! adapters translate them into a target's verified effects and
//! degrade honestly (`resolve_material`) when a target cannot blur
//! or when the user asks for reduced motion / gaming performance.
//!
//! Readability is computed, not guessed: the glass color is
//! composited over a white and a black backdrop (the worst cases
//! for a wallpaper) and text contrast is checked against WCAG AA.

use serde::{Deserialize, Serialize};

use crate::validate::ValidationError;

/// Named glass looks. `Custom` means the values were edited away
/// from a preset; the values themselves are always authoritative.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GlassPreset {
    Milky,
    Dark,
    LightTable,
    Custom,
}

impl GlassPreset {
    pub fn as_str(&self) -> &'static str {
        match self {
            GlassPreset::Milky => "milky",
            GlassPreset::Dark => "dark",
            GlassPreset::LightTable => "light-table",
            GlassPreset::Custom => "custom",
        }
    }
}

/// One translucent surface material. All strengths are `0..=1`;
/// `blur` and `radius` are logical pixels; `tint` is `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlassMaterial {
    pub preset: GlassPreset,
    pub opacity: f64,
    pub blur: f64,
    pub tint: String,
    pub tint_strength: f64,
    pub rim: f64,
    pub noise: f64,
    pub glow: f64,
    pub radius: f64,
}

impl Default for GlassMaterial {
    fn default() -> Self {
        glass_presets()
            .into_iter()
            .next()
            .map(|(_, material)| material)
            .expect("glass presets are never empty")
    }
}

/// Named motion feels. `None` disables animation outright.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionPreset {
    Calm,
    Spring,
    Snappy,
    None,
}

impl MotionPreset {
    pub fn as_str(&self) -> &'static str {
        match self {
            MotionPreset::Calm => "calm",
            MotionPreset::Spring => "spring",
            MotionPreset::Snappy => "snappy",
            MotionPreset::None => "none",
        }
    }
}

/// Spring animation intent plus the two escape hatches:
/// `reduced_motion` (accessibility: no animation) and
/// `gaming_fallback` (while gaming, drop blur and animation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionTokens {
    pub preset: MotionPreset,
    pub stiffness: f64,
    pub damping: f64,
    pub mass: f64,
    pub duration_ms: f64,
    #[serde(default)]
    pub reduced_motion: bool,
    #[serde(default)]
    pub gaming_fallback: bool,
}

impl Default for MotionTokens {
    fn default() -> Self {
        motion_presets()
            .into_iter()
            .next()
            .map(|(_, tokens)| tokens)
            .expect("motion presets are never empty")
    }
}

/// The material layer of a rice. Optional in the rice JSON: rices
/// written before Milestone T have no material and round-trip
/// without one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialLayer {
    pub glass: GlassMaterial,
    pub motion: MotionTokens,
}

/// Built-in glass presets as `(id, material)`; the id matches the
/// material's `preset` value. Values are Studio's own.
pub fn glass_presets() -> Vec<(&'static str, GlassMaterial)> {
    vec![
        (
            "milky",
            GlassMaterial {
                preset: GlassPreset::Milky,
                opacity: 0.7,
                blur: 24.0,
                tint: "#ffffff".into(),
                tint_strength: 0.8,
                rim: 0.6,
                noise: 0.08,
                glow: 0.25,
                radius: 20.0,
            },
        ),
        (
            "dark",
            GlassMaterial {
                preset: GlassPreset::Dark,
                opacity: 0.8,
                blur: 28.0,
                tint: "#10131c".into(),
                tint_strength: 0.85,
                rim: 0.45,
                noise: 0.06,
                glow: 0.35,
                radius: 20.0,
            },
        ),
        (
            "light-table",
            GlassMaterial {
                preset: GlassPreset::LightTable,
                opacity: 0.85,
                blur: 18.0,
                tint: "#f4f1ea".into(),
                tint_strength: 0.85,
                rim: 0.7,
                noise: 0.04,
                glow: 0.15,
                radius: 24.0,
            },
        ),
    ]
}

/// Built-in motion presets as `(id, tokens)`; the id matches the
/// tokens' `preset` value. Every preset keeps the gaming fallback
/// on; reduced motion is the user's own switch and stays off.
pub fn motion_presets() -> Vec<(&'static str, MotionTokens)> {
    let tokens = |preset, stiffness, damping, mass, duration_ms| MotionTokens {
        preset,
        stiffness,
        damping,
        mass,
        duration_ms,
        reduced_motion: false,
        gaming_fallback: true,
    };
    vec![
        ("calm", tokens(MotionPreset::Calm, 120.0, 18.0, 1.0, 320.0)),
        (
            "spring",
            tokens(MotionPreset::Spring, 220.0, 14.0, 1.0, 420.0),
        ),
        (
            "snappy",
            tokens(MotionPreset::Snappy, 420.0, 28.0, 0.8, 180.0),
        ),
        // Values stay inside the valid ranges; `resolve_material`
        // turns the duration off for this preset.
        ("none", tokens(MotionPreset::None, 1000.0, 100.0, 1.0, 0.0)),
    ]
}

fn check_range(errors: &mut Vec<ValidationError>, label: String, value: f64, min: f64, max: f64) {
    if !value.is_finite() || value < min || value > max {
        errors.push(ValidationError::new(
            label,
            format!("must be a number in [{min}, {max}], got {value}"),
        ));
    }
}

/// Strict `#rrggbb` (the stored tint form; alpha lives in opacity).
fn is_rrggbb(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

impl MaterialLayer {
    /// Semantic validation mirroring the JSON Schema, with paths
    /// rooted at `material`. Empty = valid.
    pub fn validate(&self) -> Vec<ValidationError> {
        self.validate_at("material")
    }

    pub(crate) fn validate_at(&self, prefix: &str) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let glass = &self.glass;
        check_range(
            &mut errors,
            format!("{prefix}.glass.opacity"),
            glass.opacity,
            0.0,
            1.0,
        );
        check_range(
            &mut errors,
            format!("{prefix}.glass.blur"),
            glass.blur,
            0.0,
            64.0,
        );
        if !is_rrggbb(&glass.tint) {
            errors.push(ValidationError::new(
                format!("{prefix}.glass.tint"),
                format!("must be a #rrggbb hex color, got {:?}", glass.tint),
            ));
        }
        check_range(
            &mut errors,
            format!("{prefix}.glass.tintStrength"),
            glass.tint_strength,
            0.0,
            1.0,
        );
        check_range(
            &mut errors,
            format!("{prefix}.glass.rim"),
            glass.rim,
            0.0,
            1.0,
        );
        check_range(
            &mut errors,
            format!("{prefix}.glass.noise"),
            glass.noise,
            0.0,
            1.0,
        );
        check_range(
            &mut errors,
            format!("{prefix}.glass.glow"),
            glass.glow,
            0.0,
            1.0,
        );
        check_range(
            &mut errors,
            format!("{prefix}.glass.radius"),
            glass.radius,
            0.0,
            64.0,
        );

        let motion = &self.motion;
        check_range(
            &mut errors,
            format!("{prefix}.motion.stiffness"),
            motion.stiffness,
            1.0,
            1000.0,
        );
        check_range(
            &mut errors,
            format!("{prefix}.motion.damping"),
            motion.damping,
            1.0,
            100.0,
        );
        check_range(
            &mut errors,
            format!("{prefix}.motion.mass"),
            motion.mass,
            0.1,
            10.0,
        );
        check_range(
            &mut errors,
            format!("{prefix}.motion.durationMs"),
            motion.duration_ms,
            0.0,
            2000.0,
        );
        errors
    }
}

fn parse_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let digits = hex.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&digits[range], 16)
            .ok()
            .map(|v| f64::from(v) / 255.0)
    };
    Some((channel(0..2)?, channel(2..4)?, channel(4..6)?))
}

fn to_hex(rgb: (f64, f64, f64)) -> String {
    let channel = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(rgb.0),
        channel(rgb.1),
        channel(rgb.2)
    )
}

/// WCAG contrast ratio between two `#rrggbb` colors, `1.0..=21.0`
/// (black on white is 21). An unparsable color yields `1.0` (no
/// contrast) rather than a guess. Delegates to the palette engine
/// so the whole core shares one luminance definition.
pub fn contrast_ratio(fg_hex: &str, bg_hex: &str) -> f64 {
    crate::palette::contrast_ratio(fg_hex, bg_hex).unwrap_or(1.0)
}

/// The color a glass surface effectively shows over a backdrop:
/// the backdrop mixed toward the tint by `opacity` (the tint layer
/// alpha; `tint_strength` drives saturation boost in renderers,
/// mirroring `materialLogic.js` so editor and core agree)
/// (the surface covers `opacity` of the backdrop, and the tint
/// colors that coverage with `tint_strength`). Returns lowercase
/// `#rrggbb`; an unparsable tint or backdrop is treated as black.
pub fn composite_over(glass: &GlassMaterial, backdrop_hex: &str) -> String {
    let tint = parse_rgb(&glass.tint).unwrap_or((0.0, 0.0, 0.0));
    let backdrop = parse_rgb(backdrop_hex).unwrap_or((0.0, 0.0, 0.0));
    let alpha = glass.opacity.clamp(0.0, 1.0);
    let mix = |from: f64, to: f64| from + (to - from) * alpha;
    to_hex((
        mix(backdrop.0, tint.0),
        mix(backdrop.1, tint.1),
        mix(backdrop.2, tint.2),
    ))
}

/// Text readability on a glass surface over the two worst-case
/// backdrops. `over_light` / `over_dark` are the WCAG contrast
/// ratios of the text color against the glass composited over
/// `#ffffff` / `#000000`; the `passes_aa_*` flags use the WCAG AA
/// normal-text threshold of 4.5.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadabilityReport {
    pub over_light: f64,
    pub over_dark: f64,
    pub passes_aa_light: bool,
    pub passes_aa_dark: bool,
}

/// WCAG AA contrast threshold for normal text.
pub const AA_CONTRAST: f64 = 4.5;

pub fn readability(glass: &GlassMaterial, text_hex: &str) -> ReadabilityReport {
    let over_light = contrast_ratio(text_hex, &composite_over(glass, "#ffffff"));
    let over_dark = contrast_ratio(text_hex, &composite_over(glass, "#000000"));
    ReadabilityReport {
        over_light,
        over_dark,
        passes_aa_light: over_light >= AA_CONTRAST,
        passes_aa_dark: over_dark >= AA_CONTRAST,
    }
}

/// A material after environment degradation: what an adapter may
/// actually render. `blur_degraded` says blur was requested but
/// turned off; `motion_disabled` says animations must not run
/// (duration is forced to 0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedMaterial {
    pub glass: GlassMaterial,
    pub motion: MotionTokens,
    pub blur_degraded: bool,
    pub motion_disabled: bool,
}

/// Resolve a material for an environment:
///
/// - without blur support, blur becomes 0 and the degradation is
///   flagged (never silently pretended);
/// - while `gaming` with the gaming fallback on, blur and
///   animation are both turned off;
/// - `reduced_motion` (or the `none` preset) forces duration 0.
pub fn resolve_material(
    material: &MaterialLayer,
    blur_supported: bool,
    gaming: bool,
) -> ResolvedMaterial {
    let mut glass = material.glass.clone();
    let mut motion = material.motion.clone();
    let mut blur_degraded = false;
    let mut motion_disabled = false;

    if !blur_supported && glass.blur > 0.0 {
        glass.blur = 0.0;
        blur_degraded = true;
    }
    if gaming && motion.gaming_fallback {
        if glass.blur > 0.0 {
            glass.blur = 0.0;
            blur_degraded = true;
        }
        motion_disabled = true;
    }
    if motion.reduced_motion || motion.preset == MotionPreset::None {
        motion_disabled = true;
    }
    if motion_disabled {
        motion.duration_ms = 0.0;
    }
    ResolvedMaterial {
        glass,
        motion,
        blur_degraded,
        motion_disabled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_valid_and_ids_match() {
        for (id, glass) in glass_presets() {
            assert_eq!(id, glass.preset.as_str());
            let layer = MaterialLayer {
                glass,
                motion: MotionTokens::default(),
            };
            assert_eq!(layer.validate(), vec![], "glass preset {id}");
        }
        for (id, motion) in motion_presets() {
            assert_eq!(id, motion.preset.as_str());
            let layer = MaterialLayer {
                glass: GlassMaterial::default(),
                motion,
            };
            assert_eq!(layer.validate(), vec![], "motion preset {id}");
        }
        assert_eq!(MaterialLayer::default().validate(), vec![]);
    }

    #[test]
    fn validation_rejects_out_of_range_and_bad_hex() {
        let mut layer = MaterialLayer::default();
        layer.glass.opacity = 1.5;
        layer.glass.blur = 65.0;
        layer.glass.tint = "milky".into();
        layer.glass.tint_strength = -0.1;
        layer.glass.radius = 100.0;
        layer.motion.stiffness = 0.0;
        layer.motion.damping = 101.0;
        layer.motion.mass = 0.01;
        layer.motion.duration_ms = 2001.0;
        let errors = layer.validate();
        let paths: Vec<&str> = errors.iter().map(|e| e.path.as_str()).collect();
        for expected in [
            "material.glass.opacity",
            "material.glass.blur",
            "material.glass.tint",
            "material.glass.tintStrength",
            "material.glass.radius",
            "material.motion.stiffness",
            "material.motion.damping",
            "material.motion.mass",
            "material.motion.durationMs",
        ] {
            assert!(paths.contains(&expected), "{expected} in {paths:?}");
        }
        // #rrggbbaa is not the stored tint form.
        layer = MaterialLayer::default();
        layer.glass.tint = "#ffffffcc".into();
        assert!(layer
            .validate()
            .iter()
            .any(|e| e.path == "material.glass.tint"));
    }

    #[test]
    fn json_is_camel_case_and_round_trips() {
        let layer = MaterialLayer::default();
        let json = serde_json::to_string(&layer).unwrap();
        assert!(json.contains("\"preset\":\"milky\""), "{json}");
        assert!(json.contains("\"tintStrength\""), "{json}");
        assert!(json.contains("\"durationMs\""), "{json}");
        assert!(json.contains("\"reducedMotion\":false"), "{json}");
        let round: MaterialLayer = serde_json::from_str(&json).unwrap();
        assert_eq!(round, layer);
        // light-table preset spelling.
        let light = &glass_presets()[2].1;
        assert_eq!(
            serde_json::to_string(&light.preset).unwrap(),
            "\"light-table\""
        );
    }

    #[test]
    fn contrast_black_white_is_21() {
        assert!((contrast_ratio("#000000", "#ffffff") - 21.0).abs() < 0.01);
        assert!((contrast_ratio("#ffffff", "#000000") - 21.0).abs() < 0.01);
        assert!((contrast_ratio("#808080", "#808080") - 1.0).abs() < 0.001);
        assert_eq!(contrast_ratio("nope", "#ffffff"), 1.0);
    }

    #[test]
    fn composite_over_mixes_backdrop_toward_tint() {
        let mut glass = GlassMaterial {
            opacity: 1.0,
            tint_strength: 1.0,
            tint: "#ff0000".into(),
            ..GlassMaterial::default()
        };
        // Full coverage, full tint: the tint itself.
        assert_eq!(composite_over(&glass, "#0000ff"), "#ff0000");
        // No coverage: the backdrop shows through.
        glass.opacity = 0.0;
        assert_eq!(composite_over(&glass, "#0000ff"), "#0000ff");
        // Half coverage: halfway between backdrop and tint.
        glass.opacity = 0.5;
        glass.tint = "#ffffff".into();
        assert_eq!(composite_over(&glass, "#000000"), "#808080");
    }

    #[test]
    fn readability_reports_worst_case_backdrops() {
        // Opaque dark glass: white text passes over both backdrops.
        let dark = glass_presets()
            .into_iter()
            .find(|(id, _)| *id == "dark")
            .unwrap()
            .1;
        let report = readability(&dark, "#ffffff");
        assert!(report.passes_aa_light, "{report:?}");
        assert!(report.passes_aa_dark, "{report:?}");
        // The light presets pass AA with black text over both
        // worst-case backdrops.
        for (id, glass) in glass_presets() {
            if id == "dark" {
                continue;
            }
            let report = readability(&glass, "#000000");
            assert!(report.passes_aa_light, "{id} {report:?}");
            assert!(report.passes_aa_dark, "{id} {report:?}");
        }
        // Nearly transparent glass: white text fails over a white
        // backdrop but passes over a black one.
        let clear = GlassMaterial {
            opacity: 0.05,
            tint_strength: 0.1,
            ..GlassMaterial::default()
        };
        let report = readability(&clear, "#ffffff");
        assert!(!report.passes_aa_light, "{report:?}");
        assert!(report.passes_aa_dark, "{report:?}");
        assert!(report.over_dark > report.over_light);
    }

    #[test]
    fn resolve_degrades_blur_and_motion_honestly() {
        let layer = MaterialLayer::default();
        assert!(layer.glass.blur > 0.0);

        // Full support, not gaming: unchanged.
        let resolved = resolve_material(&layer, true, false);
        assert_eq!(resolved.glass, layer.glass);
        assert_eq!(resolved.motion, layer.motion);
        assert!(!resolved.blur_degraded);
        assert!(!resolved.motion_disabled);

        // No blur support: blur off, flagged, motion untouched.
        let resolved = resolve_material(&layer, false, false);
        assert_eq!(resolved.glass.blur, 0.0);
        assert!(resolved.blur_degraded);
        assert!(!resolved.motion_disabled);
        assert_eq!(resolved.motion.duration_ms, layer.motion.duration_ms);

        // Gaming with fallback: blur and animation off.
        let resolved = resolve_material(&layer, true, true);
        assert_eq!(resolved.glass.blur, 0.0);
        assert!(resolved.blur_degraded);
        assert!(resolved.motion_disabled);
        assert_eq!(resolved.motion.duration_ms, 0.0);

        // Gaming without fallback: unchanged.
        let mut no_fallback = layer.clone();
        no_fallback.motion.gaming_fallback = false;
        let resolved = resolve_material(&no_fallback, true, true);
        assert_eq!(resolved.glass.blur, layer.glass.blur);
        assert!(!resolved.motion_disabled);

        // Reduced motion forces duration 0, blur stays.
        let mut reduced = layer.clone();
        reduced.motion.reduced_motion = true;
        let resolved = resolve_material(&reduced, true, false);
        assert!(resolved.motion_disabled);
        assert_eq!(resolved.motion.duration_ms, 0.0);
        assert_eq!(resolved.glass.blur, layer.glass.blur);
        assert!(!resolved.blur_degraded);

        // The none preset disables motion even with a duration set.
        let mut none = layer.clone();
        none.motion.preset = MotionPreset::None;
        none.motion.duration_ms = 300.0;
        let resolved = resolve_material(&none, true, false);
        assert!(resolved.motion_disabled);
        assert_eq!(resolved.motion.duration_ms, 0.0);
    }

    #[test]
    fn rice_round_trips_without_and_with_material() {
        use crate::rice::{canonical_rice_json, rice_from_template, RiceProject};
        use crate::theme::ThemeTokens;

        let tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        // Without canvas/material: keys absent, round-trip exact
        // (older rices keep their shape).
        let rice = rice_from_template("cozy-top", "X", tokens).unwrap();
        assert!(rice.canvas.is_none() && rice.material.is_none());
        let json = canonical_rice_json(&rice);
        assert!(!json.contains("\"canvas\":"), "{json}");
        assert!(!json.contains("\"material\":"), "{json}");
        assert_eq!(RiceProject::from_json(&json).unwrap(), rice);

        // With a material: present, valid, round-trip exact.
        let mut with_material = rice.clone();
        with_material.material = Some(MaterialLayer::default());
        assert_eq!(with_material.validate(), vec![]);
        let json = canonical_rice_json(&with_material);
        assert!(json.contains("\"material\":"), "{json}");
        assert_eq!(RiceProject::from_json(&json).unwrap(), with_material);

        // An invalid material surfaces through rice validation.
        let mut invalid = rice;
        let mut layer = MaterialLayer::default();
        layer.glass.blur = 500.0;
        invalid.material = Some(layer);
        assert!(invalid
            .validate()
            .iter()
            .any(|e| e.path == "material.glass.blur"));
    }
}
