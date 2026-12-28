//! Wallpaper blueprints (Milestone V): a shareable snapshot of a
//! look — palette extracted in OKLab, glass/motion material,
//! per-resolution canvas variants and credits — with an isolated
//! preview diff before anything is applied.
//!
//! Safety rules from the analysis: a blueprint is pure data. It
//! carries no scripts, commands, URLs or file paths, applying it
//! never overwrites roles the user marked as their own overrides,
//! and locked colors survive palette regeneration exactly.

use serde::{Deserialize, Serialize};

use crate::canvas::CanvasLayer;
use crate::material::MaterialLayer;
use crate::validate::{is_hex_color, is_safe_text, ValidationError};

pub const BLUEPRINT_SCHEMA: &str = "scarlix.blueprint";
pub const BLUEPRINT_VERSION: &str = "1.0.0";
pub const MAX_BLUEPRINT_COLORS: usize = 32;
pub const MAX_BLUEPRINT_VARIANTS: usize = 8;
pub const MAX_SAMPLES: usize = 4096;

/// OKLab color (Björn Ottosson): perceptually uniform, so palette
/// clustering and distance behave like human vision, unlike RGB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Parse `#rrggbb` into linear sRGB components.
pub fn hex_to_linear(hex: &str) -> Option<(f64, f64, f64)> {
    if !is_hex_color(hex) || hex.len() != 7 {
        return None;
    }
    let parse = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&hex[range], 16)
            .ok()
            .map(|v| srgb_to_linear(f64::from(v) / 255.0))
    };
    Some((parse(1..3)?, parse(3..5)?, parse(5..7)?))
}

pub fn hex_to_oklab(hex: &str) -> Option<Oklab> {
    let (r, g, b) = hex_to_linear(hex)?;
    let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
    let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
    let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    Some(Oklab {
        l: 0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        a: 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        b: 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    })
}

/// Convert back to `#rrggbb`, clamping out-of-gamut channels.
pub fn oklab_to_hex(color: Oklab) -> String {
    let l = color.l + 0.396_337_777_4 * color.a + 0.215_803_757_3 * color.b;
    let m = color.l - 0.105_561_345_8 * color.a - 0.063_854_172_8 * color.b;
    let s = color.l - 0.089_484_177_5 * color.a - 1.291_485_548_0 * color.b;
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    let r = 4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s;
    let g = -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s;
    let channel = |c: f64| {
        (linear_to_srgb(c.clamp(0.0, 1.0)) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    format!("#{:02x}{:02x}{:02x}", channel(r), channel(g), channel(b))
}

/// Perceptual distance in OKLab (ΔE_OK).
pub fn oklab_distance(a: Oklab, b: Oklab) -> f64 {
    ((a.l - b.l).powi(2) + (a.a - b.a).powi(2) + (a.b - b.b).powi(2)).sqrt()
}

/// One sampled wallpaper color with its share of the image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorSample {
    pub hex: String,
    pub weight: f64,
}

/// A color the user pinned to a role; regeneration keeps it exact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockedColor {
    pub role: String,
    pub hex: String,
}

/// Deterministic weighted k-means in OKLab, seeded by farthest
/// point sampling so the same wallpaper always yields the same
/// palette. Locked colors are returned first, unchanged, and
/// samples near them do not pull a second cluster onto the lock.
pub fn palette_from_samples(
    samples: &[ColorSample],
    locks: &[LockedColor],
    count: usize,
) -> Result<Vec<LockedColor>, ValidationError> {
    if samples.is_empty() || samples.len() > MAX_SAMPLES {
        return Err(ValidationError::new(
            "blueprint.samples",
            format!("between 1 and {MAX_SAMPLES} samples required"),
        ));
    }
    if count == 0 || count > MAX_BLUEPRINT_COLORS {
        return Err(ValidationError::new(
            "blueprint.count",
            format!("count must be in 1..={MAX_BLUEPRINT_COLORS}"),
        ));
    }
    let mut points: Vec<(Oklab, f64)> = Vec::with_capacity(samples.len());
    for sample in samples {
        let color = hex_to_oklab(&sample.hex).ok_or_else(|| {
            ValidationError::new("blueprint.samples", format!("bad color '{}'", sample.hex))
        })?;
        if !sample.weight.is_finite() || sample.weight <= 0.0 {
            return Err(ValidationError::new(
                "blueprint.samples",
                "sample weights must be positive",
            ));
        }
        points.push((color, sample.weight));
    }
    for lock in locks {
        if hex_to_oklab(&lock.hex).is_none() || !is_safe_text(&lock.role, 64) {
            return Err(ValidationError::new(
                "blueprint.locks",
                format!("bad locked color for role '{}'", lock.role),
            ));
        }
    }

    let wanted = count.saturating_sub(locks.len());
    let mut result: Vec<LockedColor> = locks.to_vec();
    if wanted == 0 {
        return Ok(result);
    }

    // Seed: heaviest sample first, then farthest from chosen seeds
    // and from locks.
    let lock_points: Vec<Oklab> = locks.iter().filter_map(|l| hex_to_oklab(&l.hex)).collect();
    let mut centers: Vec<Oklab> = Vec::new();
    let heaviest = points
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(c, _)| *c)
        .expect("samples non-empty");
    centers.push(heaviest);
    while centers.len() < wanted.min(points.len()) {
        let mut best: Option<(Oklab, f64)> = None;
        for (point, weight) in &points {
            let nearest = centers
                .iter()
                .chain(lock_points.iter())
                .map(|c| oklab_distance(*point, *c))
                .fold(f64::INFINITY, f64::min);
            let score = nearest * weight.sqrt();
            if best.is_none_or(|(_, s)| score > s) {
                best = Some((*point, score));
            }
        }
        match best {
            Some((point, score)) if score > 1e-9 => centers.push(point),
            _ => break,
        }
    }

    // Weighted Lloyd iterations, fixed count for determinism.
    for _ in 0..32 {
        let mut sums = vec![(0.0f64, 0.0f64, 0.0f64, 0.0f64); centers.len()];
        for (point, weight) in &points {
            let nearest = centers
                .iter()
                .enumerate()
                .min_by(|a, b| {
                    oklab_distance(*point, *a.1).total_cmp(&oklab_distance(*point, *b.1))
                })
                .map(|(i, _)| i)
                .expect("centers non-empty");
            let sum = &mut sums[nearest];
            sum.0 += point.l * weight;
            sum.1 += point.a * weight;
            sum.2 += point.b * weight;
            sum.3 += weight;
        }
        for (center, sum) in centers.iter_mut().zip(sums.iter()) {
            if sum.3 > 0.0 {
                *center = Oklab {
                    l: sum.0 / sum.3,
                    a: sum.1 / sum.3,
                    b: sum.2 / sum.3,
                };
            }
        }
    }

    // Darkest first: role order background -> accent reads naturally.
    centers.sort_by(|a, b| a.l.total_cmp(&b.l));
    for (i, center) in centers.iter().enumerate() {
        result.push(LockedColor {
            role: format!("color{}", i + 1),
            hex: oklab_to_hex(*center),
        });
    }
    Ok(result)
}

/// One palette entry of a blueprint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintColor {
    pub role: String,
    pub hex: String,
    #[serde(default)]
    pub locked: bool,
}

/// Canvas variant for one resolution class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolutionVariant {
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas: Option<CanvasLayer>,
}

/// A shareable look snapshot. Pure data: no scripts, URLs or
/// paths anywhere; validation enforces that on import.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Blueprint {
    pub schema: String,
    pub version: String,
    pub name: String,
    pub author: String,
    /// Credit line for the wallpaper / original look author.
    #[serde(default)]
    pub credits: String,
    /// Wallpaper display name only, never a path or URL.
    #[serde(default)]
    pub wallpaper_name: String,
    pub palette: Vec<BlueprintColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<MaterialLayer>,
    #[serde(default)]
    pub variants: Vec<ResolutionVariant>,
}

fn reject_active_content(errors: &mut Vec<ValidationError>, field: &str, value: &str) {
    let lower = value.to_lowercase();
    if lower.contains("://")
        || lower.contains("javascript:")
        || value.contains(['/', '\\', ';', '`', '$'])
        || value.contains("..")
    {
        errors.push(ValidationError::new(
            field.to_string(),
            "must be plain text without URLs, paths or shell characters",
        ));
    }
}

impl Blueprint {
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.schema != BLUEPRINT_SCHEMA {
            errors.push(ValidationError::new(
                "blueprint.schema",
                format!("must be '{BLUEPRINT_SCHEMA}'"),
            ));
        }
        if self.version != BLUEPRINT_VERSION {
            errors.push(ValidationError::new(
                "blueprint.version",
                format!("unsupported blueprint version '{}'", self.version),
            ));
        }
        for (field, value, max) in [
            ("blueprint.name", &self.name, 128),
            ("blueprint.author", &self.author, 128),
        ] {
            if !is_safe_text(value, max) {
                errors.push(ValidationError::new(field, "must be bounded safe text"));
            }
            reject_active_content(&mut errors, field, value);
        }
        for (field, value) in [
            ("blueprint.credits", &self.credits),
            ("blueprint.wallpaperName", &self.wallpaper_name),
        ] {
            if !value.is_empty() && !is_safe_text(value, 256) {
                errors.push(ValidationError::new(field, "must be bounded safe text"));
            }
            reject_active_content(&mut errors, field, value);
        }
        if self.palette.is_empty() || self.palette.len() > MAX_BLUEPRINT_COLORS {
            errors.push(ValidationError::new(
                "blueprint.palette",
                format!("between 1 and {MAX_BLUEPRINT_COLORS} colors required"),
            ));
        }
        let mut roles: Vec<&str> = Vec::new();
        for (i, color) in self.palette.iter().enumerate() {
            let at = format!("blueprint.palette[{i}]");
            if !is_safe_text(&color.role, 64) {
                errors.push(ValidationError::new(
                    format!("{at}.role"),
                    "must be bounded safe text",
                ));
            }
            if roles.contains(&color.role.as_str()) {
                errors.push(ValidationError::new(
                    format!("{at}.role"),
                    format!("duplicate role '{}'", color.role),
                ));
            }
            roles.push(&color.role);
            if hex_to_oklab(&color.hex).is_none() {
                errors.push(ValidationError::new(
                    format!("{at}.hex"),
                    format!("bad color '{}'", color.hex),
                ));
            }
        }
        if let Some(material) = &self.material {
            errors.extend(material.validate_at("blueprint.material"));
        }
        if self.variants.len() > MAX_BLUEPRINT_VARIANTS {
            errors.push(ValidationError::new(
                "blueprint.variants",
                format!("at most {MAX_BLUEPRINT_VARIANTS} resolution variants"),
            ));
        }
        for (i, variant) in self.variants.iter().enumerate() {
            let at = format!("blueprint.variants[{i}]");
            if !(320..=15360).contains(&variant.width) || !(200..=8640).contains(&variant.height) {
                errors.push(ValidationError::new(
                    at.clone(),
                    "resolution out of supported range",
                ));
            }
            if let Some(canvas) = &variant.canvas {
                errors.extend(canvas.validate_at(&format!("{at}.canvas")));
            }
        }
        errors
    }

    /// Variant closest to a target resolution (by pixel count),
    /// for the isolated preview.
    pub fn variant_for(&self, width: u32, height: u32) -> Option<&ResolutionVariant> {
        let target = i64::from(width) * i64::from(height);
        self.variants.iter().min_by_key(|variant| {
            (i64::from(variant.width) * i64::from(variant.height) - target).abs()
        })
    }
}

/// One line of the isolated preview diff.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintChange {
    pub field: String,
    pub from: String,
    pub to: String,
    /// True when the user's own override protects this field; the
    /// preview shows it but apply will not touch it.
    pub protected: bool,
}

/// Diff a blueprint against the current palette roles and material
/// without changing anything — the isolated preview. Roles listed
/// in `overrides` are marked protected.
pub fn blueprint_diff(
    current_palette: &[BlueprintColor],
    current_material: Option<&MaterialLayer>,
    blueprint: &Blueprint,
    overrides: &[String],
) -> Vec<BlueprintChange> {
    let mut changes = Vec::new();
    for color in &blueprint.palette {
        let from = current_palette
            .iter()
            .find(|c| c.role == color.role)
            .map(|c| c.hex.clone())
            .unwrap_or_default();
        if from != color.hex {
            changes.push(BlueprintChange {
                field: format!("palette.{}", color.role),
                from,
                to: color.hex.clone(),
                protected: overrides.iter().any(|o| o == &color.role),
            });
        }
    }
    if let Some(material) = &blueprint.material {
        let from = current_material
            .map(|m| {
                format!(
                    "{} opacity {:.2} blur {:.0}",
                    m.glass.preset.as_str(),
                    m.glass.opacity,
                    m.glass.blur
                )
            })
            .unwrap_or_default();
        let to = format!(
            "{} opacity {:.2} blur {:.0}",
            material.glass.preset.as_str(),
            material.glass.opacity,
            material.glass.blur
        );
        if from != to {
            changes.push(BlueprintChange {
                field: "material.glass".into(),
                from,
                to,
                protected: overrides.iter().any(|o| o == "material"),
            });
        }
    }
    changes
}

/// Apply a blueprint to palette + material, preserving every
/// override role exactly. Returns the new state; writing it is the
/// caller's transactional step.
pub fn apply_blueprint(
    current_palette: &[BlueprintColor],
    current_material: Option<&MaterialLayer>,
    blueprint: &Blueprint,
    overrides: &[String],
) -> (Vec<BlueprintColor>, Option<MaterialLayer>) {
    let mut palette: Vec<BlueprintColor> = current_palette.to_vec();
    for color in &blueprint.palette {
        if overrides.iter().any(|o| o == &color.role) {
            continue;
        }
        if let Some(existing) = palette.iter_mut().find(|c| c.role == color.role) {
            *existing = color.clone();
        } else {
            palette.push(color.clone());
        }
    }
    let material = if overrides.iter().any(|o| o == "material") {
        current_material.cloned()
    } else {
        blueprint
            .material
            .clone()
            .or_else(|| current_material.cloned())
    };
    (palette, material)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> Vec<ColorSample> {
        vec![
            ColorSample {
                hex: "#101018".into(),
                weight: 0.5,
            },
            ColorSample {
                hex: "#181828".into(),
                weight: 0.2,
            },
            ColorSample {
                hex: "#7c5cff".into(),
                weight: 0.15,
            },
            ColorSample {
                hex: "#2ee6c8".into(),
                weight: 0.1,
            },
            ColorSample {
                hex: "#f2f2f5".into(),
                weight: 0.05,
            },
        ]
    }

    #[test]
    fn oklab_roundtrip_is_close() {
        for hex in ["#7c5cff", "#2ee6c8", "#101018", "#f2f2f5", "#ff8800"] {
            let back = oklab_to_hex(hex_to_oklab(hex).unwrap());
            let distance = oklab_distance(hex_to_oklab(hex).unwrap(), hex_to_oklab(&back).unwrap());
            assert!(distance < 0.01, "{hex} -> {back} distance {distance}");
        }
    }

    #[test]
    fn palette_is_deterministic_and_keeps_locks() {
        let locks = vec![LockedColor {
            role: "accent".into(),
            hex: "#ff8800".into(),
        }];
        let a = palette_from_samples(&samples(), &locks, 5).unwrap();
        let b = palette_from_samples(&samples(), &locks, 5).unwrap();
        assert_eq!(a, b);
        assert_eq!(a[0], locks[0]);
        assert_eq!(a.len(), 5);
        // Darkest generated color is a dark background, not white.
        let darkest = hex_to_oklab(&a[1].hex).unwrap();
        assert!(darkest.l < 0.35, "l={}", darkest.l);
    }

    #[test]
    fn palette_rejects_bad_input() {
        assert!(palette_from_samples(&[], &[], 4).is_err());
        assert!(palette_from_samples(&samples(), &[], 0).is_err());
        let bad = vec![ColorSample {
            hex: "red".into(),
            weight: 1.0,
        }];
        assert!(palette_from_samples(&bad, &[], 2).is_err());
    }

    fn blueprint() -> Blueprint {
        Blueprint {
            schema: BLUEPRINT_SCHEMA.into(),
            version: BLUEPRINT_VERSION.into(),
            name: "Violet Night".into(),
            author: "Morena".into(),
            credits: "wallpaper by Morena".into(),
            wallpaper_name: "violet-night".into(),
            palette: vec![
                BlueprintColor {
                    role: "background".into(),
                    hex: "#101018".into(),
                    locked: false,
                },
                BlueprintColor {
                    role: "accent".into(),
                    hex: "#7c5cff".into(),
                    locked: true,
                },
            ],
            material: Some(MaterialLayer::default()),
            variants: vec![
                ResolutionVariant {
                    width: 1600,
                    height: 900,
                    canvas: None,
                },
                ResolutionVariant {
                    width: 1920,
                    height: 1080,
                    canvas: None,
                },
            ],
        }
    }

    #[test]
    fn blueprint_validates_and_picks_variant() {
        let bp = blueprint();
        assert!(bp.validate().is_empty(), "{:?}", bp.validate());
        assert_eq!(bp.variant_for(1920, 1080).unwrap().width, 1920);
        assert_eq!(bp.variant_for(1366, 768).unwrap().width, 1600);
    }

    #[test]
    fn blueprint_rejects_urls_and_paths() {
        let mut bp = blueprint();
        bp.credits = "see https://example.com/x".into();
        bp.wallpaper_name = "../etc/passwd".into();
        let errors = bp.validate();
        assert_eq!(errors.len(), 2, "{errors:?}");
    }

    #[test]
    fn diff_marks_overrides_and_apply_preserves_them() {
        let bp = blueprint();
        let current = vec![
            BlueprintColor {
                role: "background".into(),
                hex: "#000000".into(),
                locked: false,
            },
            BlueprintColor {
                role: "accent".into(),
                hex: "#ff8800".into(),
                locked: true,
            },
        ];
        let overrides = vec!["accent".to_string()];
        let diff = blueprint_diff(&current, None, &bp, &overrides);
        let accent = diff.iter().find(|c| c.field == "palette.accent").unwrap();
        assert!(accent.protected);
        let (palette, material) = apply_blueprint(&current, None, &bp, &overrides);
        assert_eq!(
            palette.iter().find(|c| c.role == "accent").unwrap().hex,
            "#ff8800"
        );
        assert_eq!(
            palette.iter().find(|c| c.role == "background").unwrap().hex,
            "#101018"
        );
        assert!(material.is_some());
    }
}
