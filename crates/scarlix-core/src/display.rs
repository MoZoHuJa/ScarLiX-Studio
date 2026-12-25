//! Display profiles (Milestone M5): the model behind Display Deck.
//!
//! Target-independent geometry and safety logic: per-output mode,
//! scale, transform, position and VRR intent; logical sizes;
//! collision detection; snapping; diff/risk classification; and the
//! auto-revert state machine for risky changes. Rendering the canvas
//! is the UI's job; applying to a real compositor is an adapter's
//! job (niri: verified `niri msg output` CLI + KDL export, see
//! `docs/adapters/niri-verification.md`).
//!
//! Safety rules:
//! - A profile with no enabled output is invalid; Studio will never
//!   plan turning every display off.
//! - Mode/scale/transform/enabled changes are *risky*: they can make
//!   a display unreadable, so applying them requires the auto-revert
//!   guard — if the user does not confirm within the timeout, the
//!   previous profile is restored. Position/VRR-only changes are not
//!   risky.
//! - Nothing here touches real hardware. Execution goes through an
//!   adapter plan the user approves; tests use the pure model and a
//!   fake clock.

use serde::{Deserialize, Serialize};

use crate::validate::ValidationError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Transform {
    Normal,
    Rotate90,
    Rotate180,
    Rotate270,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

impl Transform {
    /// Counter-clockwise rotation in degrees (niri semantics).
    pub fn degrees(self) -> u16 {
        match self {
            Transform::Normal | Transform::Flipped => 0,
            Transform::Rotate90 | Transform::Flipped90 => 90,
            Transform::Rotate180 | Transform::Flipped180 => 180,
            Transform::Rotate270 | Transform::Flipped270 => 270,
        }
    }
    pub fn swaps_axes(self) -> bool {
        matches!(self.degrees(), 90 | 270)
    }
    /// niri transform name (verified from `niri msg output … transform
    /// --help` on the installed 26.04 and the default config).
    pub fn niri_name(self) -> &'static str {
        match self {
            Transform::Normal => "normal",
            Transform::Rotate90 => "90",
            Transform::Rotate180 => "180",
            Transform::Rotate270 => "270",
            Transform::Flipped => "flipped",
            Transform::Flipped90 => "flipped-90",
            Transform::Flipped180 => "flipped-180",
            Transform::Flipped270 => "flipped-270",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VrrMode {
    Off,
    On,
    OnDemand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    /// Refresh in millihertz (119963 = 119.963 Hz), exact like niri.
    pub refresh_mhz: u32,
}

impl DisplayMode {
    pub fn label(&self) -> String {
        format!(
            "{}x{}@{:.3}",
            self.width,
            self.height,
            self.refresh_mhz as f64 / 1000.0
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputConfig {
    /// Connector name as the compositor reports it (`DP-1`, `eDP-1`).
    pub name: String,
    /// Manufacturer/model label for display, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub enabled: bool,
    pub mode: DisplayMode,
    /// Modes the output offers, when known (empty = unknown).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub available_modes: Vec<DisplayMode>,
    /// Scale ×1000 (1250 = 1.25), exact integer arithmetic.
    pub scale_milli: u32,
    pub transform: Transform,
    /// Position in logical pixels (scaled, rotated space).
    pub x: i64,
    pub y: i64,
    pub vrr: VrrMode,
    /// Whether the output supports VRR; `None` = unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vrr_supported: Option<bool>,
}

impl OutputConfig {
    /// Logical (scaled, rotated) size in pixels.
    pub fn logical_size(&self) -> (i64, i64) {
        let (w, h) = if self.transform.swaps_axes() {
            (self.mode.height, self.mode.width)
        } else {
            (self.mode.width, self.mode.height)
        };
        let scale = self.scale_milli.max(1) as i64;
        (
            (w as i64 * 1000 + scale / 2) / scale,
            (h as i64 * 1000 + scale / 2) / scale,
        )
    }
    pub fn rect(&self) -> (i64, i64, i64, i64) {
        let (w, h) = self.logical_size();
        (self.x, self.y, self.x + w, self.y + h)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayProfile {
    pub id: String,
    pub name: String,
    pub outputs: Vec<OutputConfig>,
}

impl DisplayProfile {
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.outputs.is_empty() {
            errors.push(ValidationError::new(
                "outputs",
                "at least one output is required",
            ));
        }
        if !self.outputs.iter().any(|o| o.enabled) {
            errors.push(ValidationError::new(
                "outputs",
                "at least one output must stay enabled; turning every display off is refused",
            ));
        }
        let mut names: Vec<&str> = Vec::new();
        for (i, output) in self.outputs.iter().enumerate() {
            let path = format!("outputs[{i}]");
            if output.name.trim().is_empty()
                || !output
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                errors.push(ValidationError::new(
                    format!("{path}.name"),
                    "must be a connector name like DP-1 or eDP-1",
                ));
            }
            if names.contains(&output.name.as_str()) {
                errors.push(ValidationError::new(
                    format!("{path}.name"),
                    "duplicate output name",
                ));
            }
            names.push(&output.name);
            if !(320..=16384).contains(&output.mode.width)
                || !(200..=16384).contains(&output.mode.height)
            {
                errors.push(ValidationError::new(
                    format!("{path}.mode"),
                    "resolution outside sane bounds",
                ));
            }
            if !(10_000..=1_000_000).contains(&output.mode.refresh_mhz) {
                errors.push(ValidationError::new(
                    format!("{path}.mode.refreshMhz"),
                    "refresh must be between 10 Hz and 1000 Hz",
                ));
            }
            if !(250..=4000).contains(&output.scale_milli) {
                errors.push(ValidationError::new(
                    format!("{path}.scaleMilli"),
                    "scale must be between 0.25 and 4.0",
                ));
            }
            if !output.available_modes.is_empty() && !output.available_modes.contains(&output.mode)
            {
                errors.push(ValidationError::new(
                    format!("{path}.mode"),
                    "mode is not in the output's available modes",
                ));
            }
            if output.vrr != VrrMode::Off && output.vrr_supported == Some(false) {
                errors.push(ValidationError::new(
                    format!("{path}.vrr"),
                    "output does not support VRR",
                ));
            }
        }
        for collision in collisions(self) {
            errors.push(ValidationError::new(
                "outputs",
                format!(
                    "{} overlaps {}; overlapping outputs are placed automatically by the compositor, not where you put them",
                    collision.0, collision.1
                ),
            ));
        }
        errors
    }

    pub fn enabled_count(&self) -> usize {
        self.outputs.iter().filter(|o| o.enabled).count()
    }
}

/// Overlapping enabled output pairs (touching edges is fine).
pub fn collisions(profile: &DisplayProfile) -> Vec<(String, String)> {
    let enabled: Vec<&OutputConfig> = profile.outputs.iter().filter(|o| o.enabled).collect();
    let mut out = Vec::new();
    for i in 0..enabled.len() {
        for j in (i + 1)..enabled.len() {
            let (ax1, ay1, ax2, ay2) = enabled[i].rect();
            let (bx1, by1, bx2, by2) = enabled[j].rect();
            if ax1 < bx2 && bx1 < ax2 && ay1 < by2 && by1 < ay2 {
                out.push((enabled[i].name.clone(), enabled[j].name.clone()));
            }
        }
    }
    out
}

/// Snap a moving output's position to neighbours' edges (and to
/// alignment with their edges) within `threshold` logical pixels.
/// Returns the snapped position; pure geometry, shared semantics
/// with the Display Deck canvas.
pub fn snap_position(
    moving: &OutputConfig,
    x: i64,
    y: i64,
    others: &[OutputConfig],
    threshold: i64,
) -> (i64, i64) {
    let (w, h) = moving.logical_size();
    let mut best_x = x;
    let mut best_dx = threshold + 1;
    let mut best_y = y;
    let mut best_dy = threshold + 1;
    for other in others.iter().filter(|o| o.enabled && o.name != moving.name) {
        let (ox1, oy1, ox2, oy2) = other.rect();
        // Candidate x: flush right, flush left, aligned left, aligned right.
        for candidate in [ox2, ox1 - w, ox1, ox2 - w] {
            let d = (candidate - x).abs();
            if d < best_dx {
                best_dx = d;
                best_x = candidate;
            }
        }
        for candidate in [oy2, oy1 - h, oy1, oy2 - h] {
            let d = (candidate - y).abs();
            if d < best_dy {
                best_dy = d;
                best_y = candidate;
            }
        }
    }
    (
        if best_dx <= threshold { best_x } else { x },
        if best_dy <= threshold { best_y } else { y },
    )
}

/// One changed field between two profiles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayChange {
    pub output: String,
    pub field: String,
    pub from: String,
    pub to: String,
    /// Risky changes need the auto-revert guard.
    pub risky: bool,
}

pub fn diff_profiles(from: &DisplayProfile, to: &DisplayProfile) -> Vec<DisplayChange> {
    let mut changes = Vec::new();
    for target in &to.outputs {
        let Some(source) = from.outputs.iter().find(|o| o.name == target.name) else {
            changes.push(DisplayChange {
                output: target.name.clone(),
                field: "presence".into(),
                from: "absent".into(),
                to: "present".into(),
                risky: true,
            });
            continue;
        };
        let mut push = |field: &str, a: String, b: String, risky: bool| {
            if a != b {
                changes.push(DisplayChange {
                    output: target.name.clone(),
                    field: field.into(),
                    from: a,
                    to: b,
                    risky,
                });
            }
        };
        push(
            "enabled",
            source.enabled.to_string(),
            target.enabled.to_string(),
            true,
        );
        push("mode", source.mode.label(), target.mode.label(), true);
        push(
            "scale",
            format!("{:.3}", source.scale_milli as f64 / 1000.0),
            format!("{:.3}", target.scale_milli as f64 / 1000.0),
            true,
        );
        push(
            "transform",
            source.transform.niri_name().into(),
            target.transform.niri_name().into(),
            true,
        );
        push(
            "position",
            format!("{},{}", source.x, source.y),
            format!("{},{}", target.x, target.y),
            false,
        );
        push(
            "vrr",
            format!("{:?}", source.vrr),
            format!("{:?}", target.vrr),
            false,
        );
    }
    changes
}

pub fn needs_auto_revert(changes: &[DisplayChange]) -> bool {
    changes.iter().any(|c| c.risky)
}

/// Auto-revert guard state machine. The host supplies monotonic
/// seconds; tests use a fake clock. Confirming keeps the change;
/// expiry means "restore the previous profile".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoRevert {
    pub timeout_secs: u64,
    pub deadline_secs: u64,
    pub confirmed: bool,
    pub reverted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoRevertDecision {
    Waiting { remaining_secs: u64 },
    Keep,
    Revert,
}

impl AutoRevert {
    pub fn begin(now_secs: u64, timeout_secs: u64) -> Self {
        Self {
            timeout_secs: timeout_secs.clamp(5, 120),
            deadline_secs: now_secs + timeout_secs.clamp(5, 120),
            confirmed: false,
            reverted: false,
        }
    }
    pub fn confirm(&mut self) {
        self.confirmed = true;
    }
    pub fn tick(&mut self, now_secs: u64) -> AutoRevertDecision {
        if self.confirmed {
            return AutoRevertDecision::Keep;
        }
        if self.reverted {
            return AutoRevertDecision::Revert;
        }
        if now_secs >= self.deadline_secs {
            self.reverted = true;
            AutoRevertDecision::Revert
        } else {
            AutoRevertDecision::Waiting {
                remaining_secs: self.deadline_secs - now_secs,
            }
        }
    }
}

/// Sample three-output desk profile (the Display Deck reference
/// layout): portrait DP-1, laptop eDP-1, HDMI-A-1. Sample data for
/// the UI and tests — never applied to real hardware by itself.
pub fn sample_display_profile() -> DisplayProfile {
    let mode = |width, height, refresh_mhz| DisplayMode {
        width,
        height,
        refresh_mhz,
    };
    DisplayProfile {
        id: "desk-sample".into(),
        name: "Desk (sample)".into(),
        outputs: vec![
            OutputConfig {
                name: "DP-1".into(),
                label: Some("Sample portrait display".into()),
                enabled: true,
                mode: mode(2560, 1600, 119_963),
                available_modes: vec![mode(2560, 1600, 119_963), mode(1920, 1200, 59_950)],
                scale_milli: 1250,
                transform: Transform::Rotate90,
                x: 0,
                y: 0,
                vrr: VrrMode::Off,
                vrr_supported: Some(false),
            },
            OutputConfig {
                name: "eDP-1".into(),
                label: Some("Sample laptop panel".into()),
                enabled: true,
                mode: mode(2880, 1800, 120_000),
                available_modes: vec![mode(2880, 1800, 120_000), mode(1920, 1200, 60_000)],
                scale_milli: 1500,
                transform: Transform::Normal,
                x: 1280,
                y: 848,
                vrr: VrrMode::OnDemand,
                vrr_supported: Some(true),
            },
            OutputConfig {
                name: "HDMI-A-1".into(),
                label: Some("Sample external display".into()),
                enabled: true,
                mode: mode(1920, 1080, 60_000),
                available_modes: vec![mode(1920, 1080, 60_000), mode(1280, 720, 60_000)],
                scale_milli: 1000,
                transform: Transform::Normal,
                x: 3200,
                y: 0,
                vrr: VrrMode::Off,
                vrr_supported: None,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_profile_is_valid_and_collision_free() {
        let profile = sample_display_profile();
        assert_eq!(profile.validate(), vec![]);
        assert_eq!(profile.enabled_count(), 3);
        // DP-1 portrait: 2560x1600 rotated, scale 1.25 -> 1280x2048.
        assert_eq!(profile.outputs[0].logical_size(), (1280, 2048));
        // eDP-1: 2880x1800 at 1.5 -> 1920x1200.
        assert_eq!(profile.outputs[1].logical_size(), (1920, 1200));
    }

    #[test]
    fn collisions_and_all_disabled_are_rejected() {
        let mut profile = sample_display_profile();
        profile.outputs[1].x = 100;
        profile.outputs[1].y = 100;
        assert!(!collisions(&profile).is_empty());
        assert!(profile
            .validate()
            .iter()
            .any(|e| e.message.contains("overlaps")));

        let mut dark = sample_display_profile();
        for output in &mut dark.outputs {
            output.enabled = false;
        }
        assert!(dark
            .validate()
            .iter()
            .any(|e| e.message.contains("at least one")));
    }

    #[test]
    fn snapping_flush_and_aligned() {
        let profile = sample_display_profile();
        let moving = profile.outputs[1].clone(); // eDP-1, logical 1920x1200
        let others = vec![profile.outputs[0].clone()]; // DP-1 at 0,0 size 1280x2048
                                                       // Near flush-right of DP-1 (x=1280) and aligned bottom (y=848).
        assert_eq!(snap_position(&moving, 1295, 860, &others, 24), (1280, 848));
        // Far away: unchanged.
        assert_eq!(
            snap_position(&moving, 3000, 3000, &others, 24),
            (3000, 3000)
        );
    }

    #[test]
    fn diff_classifies_risk() {
        let from = sample_display_profile();
        let mut to = from.clone();
        to.outputs[0].x = 40; // position only: not risky
        let changes = diff_profiles(&from, &to);
        assert_eq!(changes.len(), 1);
        assert!(!needs_auto_revert(&changes));

        to.outputs[0].scale_milli = 1000; // scale: risky
        let changes = diff_profiles(&from, &to);
        assert!(needs_auto_revert(&changes));
        assert!(changes.iter().any(|c| c.field == "scale" && c.risky));
    }

    #[test]
    fn auto_revert_expires_unconfirmed_and_keeps_confirmed() {
        let mut guard = AutoRevert::begin(1000, 15);
        assert_eq!(
            guard.tick(1010),
            AutoRevertDecision::Waiting { remaining_secs: 5 }
        );
        assert_eq!(guard.tick(1015), AutoRevertDecision::Revert);
        assert_eq!(guard.tick(2000), AutoRevertDecision::Revert);

        let mut guard = AutoRevert::begin(1000, 15);
        guard.confirm();
        assert_eq!(guard.tick(9999), AutoRevertDecision::Keep);

        // Timeout is clamped to sane bounds.
        assert_eq!(AutoRevert::begin(0, 1).timeout_secs, 5);
        assert_eq!(AutoRevert::begin(0, 9999).timeout_secs, 120);
    }

    #[test]
    fn invalid_mode_scale_and_vrr_are_rejected() {
        let mut profile = sample_display_profile();
        profile.outputs[0].mode = DisplayMode {
            width: 800,
            height: 600,
            refresh_mhz: 60_000,
        };
        profile.outputs[0].scale_milli = 9000;
        profile.outputs[0].vrr = VrrMode::On; // vrr_supported = false
        let errors = profile.validate();
        assert!(errors.iter().any(|e| e.path.contains("mode")));
        assert!(errors.iter().any(|e| e.path.contains("scaleMilli")));
        assert!(errors.iter().any(|e| e.path.contains("vrr")));
    }
}
