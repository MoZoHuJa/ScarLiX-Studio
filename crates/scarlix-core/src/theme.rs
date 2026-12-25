//! Universal theme tokens (`theme/tokens.json`), schema
//! `schemas/theme/tokens-1.0.0.json`. Semantic names only
//! (`color.surface`, never a target-specific name). Spacing, radii,
//! border widths and blur intent are logical pixels at 1x scale;
//! adapters document any unit conversion for their target.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::validate::{
    is_hex_color, is_safe_font_family, is_supported_sudp_version, scan_secrets, ValidationError,
};

pub const REQUIRED_COLORS: [&str; 12] = [
    "background",
    "surface",
    "surfaceElevated",
    "primary",
    "secondary",
    "accent",
    "text",
    "textMuted",
    "border",
    "success",
    "warning",
    "danger",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Typography {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_base: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_regular: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_medium: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_bold: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_small: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_medium: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_large: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_width: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spacing {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xs: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub md: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xl: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Effects {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur_intent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeTokens {
    pub schema_version: String,
    pub colors: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<Typography>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<Spacing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Effects>,
}

fn check_range(
    errors: &mut Vec<ValidationError>,
    label: &str,
    value: Option<f64>,
    min: f64,
    max: f64,
) {
    if let Some(v) = value {
        if !v.is_finite() || v < min || v > max {
            errors.push(ValidationError::new(
                label,
                format!("must be a number in [{min}, {max}], got {v}"),
            ));
        }
    }
}

impl ThemeTokens {
    pub fn from_json(text: &str) -> Result<Self, ValidationError> {
        serde_json::from_str(text)
            .map_err(|e| ValidationError::new("tokens", format!("invalid JSON ({e})")))
    }

    /// Semantic validation mirroring the JSON Schema. Empty = valid.
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if !is_supported_sudp_version(&self.schema_version) {
            errors.push(ValidationError::new(
                "schemaVersion",
                format!(
                    "unsupported token schema version {:?} (major 1 required)",
                    self.schema_version
                ),
            ));
        }
        for name in REQUIRED_COLORS {
            match self.colors.get(name) {
                None => errors.push(ValidationError::new(
                    format!("colors.{name}"),
                    "required color token missing",
                )),
                Some(c) if !is_hex_color(c) => errors.push(ValidationError::new(
                    format!("colors.{name}"),
                    format!("invalid hex color {c:?}"),
                )),
                _ => {}
            }
        }
        for name in self.colors.keys() {
            if !REQUIRED_COLORS.contains(&name.as_str()) {
                errors.push(ValidationError::new(
                    format!("colors.{name}"),
                    "unknown color token",
                ));
            }
        }
        if let Some(t) = &self.typography {
            if let Some(family) = &t.family {
                if !is_safe_font_family(family) {
                    errors.push(ValidationError::new(
                        "typography.family",
                        "must be a bounded font family name without control or CSS metacharacters",
                    ));
                }
            }
            check_range(&mut errors, "typography.sizeBase", t.size_base, 8.0, 32.0);
            for (label, w) in [
                ("typography.weightRegular", t.weight_regular),
                ("typography.weightMedium", t.weight_medium),
                ("typography.weightBold", t.weight_bold),
            ] {
                check_range(&mut errors, label, w.map(f64::from), 100.0, 900.0);
            }
            check_range(
                &mut errors,
                "typography.lineHeight",
                t.line_height,
                1.0,
                2.5,
            );
        }
        if let Some(s) = &self.shape {
            for (label, v) in [
                ("shape.radiusSmall", s.radius_small),
                ("shape.radiusMedium", s.radius_medium),
                ("shape.radiusLarge", s.radius_large),
                ("shape.borderWidth", s.border_width),
            ] {
                check_range(&mut errors, label, v, 0.0, 256.0);
            }
        }
        if let Some(s) = &self.spacing {
            for (label, v) in [
                ("spacing.xs", s.xs),
                ("spacing.sm", s.sm),
                ("spacing.md", s.md),
                ("spacing.lg", s.lg),
                ("spacing.xl", s.xl),
            ] {
                check_range(&mut errors, label, v, 0.0, 256.0);
            }
        }
        if let Some(e) = &self.effects {
            check_range(
                &mut errors,
                "effects.panelOpacity",
                e.panel_opacity,
                0.0,
                1.0,
            );
            check_range(&mut errors, "effects.blurIntent", e.blur_intent, 0.0, 128.0);
        }
        if let Ok(raw) = serde_json::to_value(self) {
            scan_secrets(&raw, "tokens", &mut errors);
        }
        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_tokens_on_disk_are_valid() {
        let text = include_str!("../../../examples/themes/midnight/theme/tokens.json");
        let tokens = ThemeTokens::from_json(text).unwrap();
        assert_eq!(tokens.validate(), vec![]);
    }

    #[test]
    fn missing_invalid_unknown_colors_rejected() {
        let mut tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        tokens.colors.remove("accent");
        tokens.colors.insert("primary".into(), "purple".into());
        tokens
            .colors
            .insert("noctaliaPanelColor".into(), "#000000".into());
        let errors = tokens.validate();
        assert!(errors.iter().any(|e| e.path == "colors.accent"));
        assert!(errors.iter().any(|e| e.path == "colors.primary"));
        assert!(errors.iter().any(|e| e.message.contains("unknown")));
    }

    #[test]
    fn out_of_range_rejected() {
        let mut tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        tokens.effects.as_mut().unwrap().panel_opacity = Some(1.5);
        assert!(tokens
            .validate()
            .iter()
            .any(|e| e.path == "effects.panelOpacity"));
    }
}
