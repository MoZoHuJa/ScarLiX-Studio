//! Morph surfaces, Scenes and Looks (Milestone U): surfaces that
//! grow from a collapsed state into an expanded one (dynamic
//! island, bar cards, fullscreen bento hub), widgets synchronized
//! across surfaces, named Scenes applied in one click, and a glass
//! toggle that restores the exact previous material.
//!
//! Everything here is editor intent as data, like the canvas and
//! material layers: no target syntax, no commands, paths or URLs.
//! Adapters (primarily the generated Quickshell shell) translate
//! surfaces they can render and refuse the rest honestly; live
//! morph behaviour is verified in a session, never claimed here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::canvas::CanvasLayer;
use crate::material::{GlassMaterial, GlassPreset, MaterialLayer};
use crate::validate::{is_safe_text, ValidationError};

pub const MAX_SURFACES: usize = 32;
pub const MAX_SCENES: usize = 32;
pub const MAX_WIDGET_SLOTS: usize = 64;

/// What a morphing surface is. Adapters map kinds to verified
/// surfaces of their target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceKind {
    /// Small pill that grows into a player / notification card.
    Island,
    /// A bar segment that unfolds into cards.
    BarCard,
    /// Fullscreen bento hub opened from the bar or a hotkey.
    BentoHub,
}

impl SurfaceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SurfaceKind::Island => "island",
            SurfaceKind::BarCard => "bar-card",
            SurfaceKind::BentoHub => "bento-hub",
        }
    }
}

/// What expands a surface. Intent only; the adapter binds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MorphTrigger {
    Hover,
    Click,
    Hotkey,
    Notification,
}

impl MorphTrigger {
    pub fn as_str(&self) -> &'static str {
        match self {
            MorphTrigger::Hover => "hover",
            MorphTrigger::Click => "click",
            MorphTrigger::Hotkey => "hotkey",
            MorphTrigger::Notification => "notification",
        }
    }
}

/// Size and corner radius of one morph state, logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MorphState {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

/// Linear interpolation between morph states; `t` is clamped to
/// `0..=1` so a spring overshoot cannot produce negative sizes in
/// the editor preview (the shell may overshoot visually itself).
pub fn interpolate_state(from: MorphState, to: MorphState, t: f64) -> MorphState {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mix = |a: f64, b: f64| a + (b - a) * t;
    MorphState {
        width: mix(from.width, to.width),
        height: mix(from.height, to.height),
        radius: mix(from.radius, to.radius),
    }
}

/// One widget placed on a surface. Slots sharing a `sync_group`
/// show the same live widget on several surfaces (for example the
/// media player in the island and in the bento hub) and must name
/// the same widget, so they can never drift apart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetSlot {
    pub widget: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_group: Option<String>,
}

/// One morphing surface with its two states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MorphSurface {
    pub id: String,
    pub kind: SurfaceKind,
    pub label: String,
    pub collapsed: MorphState,
    pub expanded: MorphState,
    pub trigger: MorphTrigger,
    /// Monitor the surface belongs to; `None` = primary. A plain
    /// connector name, never a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<String>,
    #[serde(default)]
    pub widgets: Vec<WidgetSlot>,
}

/// A Scene (Look): one-click snapshot of canvas + material +
/// surfaces. Applying a scene replaces those layers wholesale;
/// the previous state is the caller's to keep for undo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas: Option<CanvasLayer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<MaterialLayer>,
    #[serde(default)]
    pub surfaces: Vec<MorphSurface>,
}

/// The morph layer of a rice. Optional in the rice JSON: older
/// rices round-trip without one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MorphLayer {
    #[serde(default)]
    pub surfaces: Vec<MorphSurface>,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_scene: Option<String>,
    /// Material saved by the glass toggle while glass is off, so
    /// toggling back restores it byte-for-byte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glass_saved: Option<MaterialLayer>,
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

fn check_state(errors: &mut Vec<ValidationError>, label: &str, state: &MorphState) {
    for (name, value, max) in [
        ("width", state.width, 7680.0),
        ("height", state.height, 4320.0),
        ("radius", state.radius, 512.0),
    ] {
        if !value.is_finite() || !(0.0..=max).contains(&value) {
            errors.push(ValidationError::new(
                format!("{label}.{name}"),
                format!("must be a number in [0, {max}], got {value}"),
            ));
        }
    }
}

fn validate_surfaces(errors: &mut Vec<ValidationError>, prefix: &str, surfaces: &[MorphSurface]) {
    if surfaces.len() > MAX_SURFACES {
        errors.push(ValidationError::new(
            prefix.to_string(),
            format!("at most {MAX_SURFACES} surfaces, got {}", surfaces.len()),
        ));
    }
    let mut seen: Vec<&str> = Vec::new();
    // sync group -> widget it must name everywhere
    let mut groups: BTreeMap<&str, &str> = BTreeMap::new();
    for (i, surface) in surfaces.iter().enumerate() {
        let at = format!("{prefix}[{i}]");
        if !is_slug(&surface.id) {
            errors.push(ValidationError::new(
                format!("{at}.id"),
                "must be a slug of lowercase letters, digits, '-' or '_'",
            ));
        }
        if seen.contains(&surface.id.as_str()) {
            errors.push(ValidationError::new(
                format!("{at}.id"),
                format!("duplicate surface id '{}'", surface.id),
            ));
        }
        seen.push(&surface.id);
        if !is_safe_text(&surface.label, 128) {
            errors.push(ValidationError::new(
                format!("{at}.label"),
                "must be bounded safe text",
            ));
        }
        check_state(errors, &format!("{at}.collapsed"), &surface.collapsed);
        check_state(errors, &format!("{at}.expanded"), &surface.expanded);
        // A morph grows: expanded must not be smaller than collapsed
        // in both dimensions, or the "expansion" is a shrink.
        if surface.expanded.width < surface.collapsed.width
            && surface.expanded.height < surface.collapsed.height
        {
            errors.push(ValidationError::new(
                format!("{at}.expanded"),
                "expanded state must not be smaller than collapsed in both dimensions",
            ));
        }
        if let Some(monitor) = &surface.monitor {
            if !is_slug(monitor) {
                errors.push(ValidationError::new(
                    format!("{at}.monitor"),
                    "must be a plain connector name slug",
                ));
            }
        }
        if surface.widgets.len() > MAX_WIDGET_SLOTS {
            errors.push(ValidationError::new(
                format!("{at}.widgets"),
                format!("at most {MAX_WIDGET_SLOTS} widget slots"),
            ));
        }
        for (j, slot) in surface.widgets.iter().enumerate() {
            let slot_at = format!("{at}.widgets[{j}]");
            if !is_slug(&slot.widget) {
                errors.push(ValidationError::new(
                    format!("{slot_at}.widget"),
                    "must be a widget id slug",
                ));
            }
            if let Some(group) = &slot.sync_group {
                if !is_slug(group) {
                    errors.push(ValidationError::new(
                        format!("{slot_at}.syncGroup"),
                        "must be a slug",
                    ));
                } else if let Some(widget) = groups.get(group.as_str()) {
                    if *widget != slot.widget {
                        errors.push(ValidationError::new(
                            format!("{slot_at}.syncGroup"),
                            format!(
                                "sync group '{group}' already shows '{widget}', \
                                 synchronized slots must show the same widget"
                            ),
                        ));
                    }
                } else {
                    groups.insert(group, &slot.widget);
                }
            }
        }
    }
}

impl MorphLayer {
    pub fn validate(&self) -> Vec<ValidationError> {
        self.validate_at("morph")
    }

    pub(crate) fn validate_at(&self, prefix: &str) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        validate_surfaces(&mut errors, &format!("{prefix}.surfaces"), &self.surfaces);
        if self.scenes.len() > MAX_SCENES {
            errors.push(ValidationError::new(
                format!("{prefix}.scenes"),
                format!("at most {MAX_SCENES} scenes"),
            ));
        }
        let mut scene_ids: Vec<&str> = Vec::new();
        for (i, scene) in self.scenes.iter().enumerate() {
            let at = format!("{prefix}.scenes[{i}]");
            if !is_slug(&scene.id) {
                errors.push(ValidationError::new(
                    format!("{at}.id"),
                    "must be a slug of lowercase letters, digits, '-' or '_'",
                ));
            }
            if scene_ids.contains(&scene.id.as_str()) {
                errors.push(ValidationError::new(
                    format!("{at}.id"),
                    format!("duplicate scene id '{}'", scene.id),
                ));
            }
            scene_ids.push(&scene.id);
            if !is_safe_text(&scene.name, 128) {
                errors.push(ValidationError::new(
                    format!("{at}.name"),
                    "must be bounded safe text",
                ));
            }
            if let Some(canvas) = &scene.canvas {
                errors.extend(canvas.validate_at(&format!("{at}.canvas")));
            }
            if let Some(material) = &scene.material {
                errors.extend(material.validate_at(&format!("{at}.material")));
            }
            validate_surfaces(&mut errors, &format!("{at}.surfaces"), &scene.surfaces);
        }
        if let Some(active) = &self.active_scene {
            if !scene_ids.contains(&active.as_str()) {
                errors.push(ValidationError::new(
                    format!("{prefix}.activeScene"),
                    format!("unknown scene '{active}'"),
                ));
            }
        }
        if let Some(saved) = &self.glass_saved {
            errors.extend(saved.validate_at(&format!("{prefix}.glassSaved")));
        }
        errors
    }

    /// Synchronized widget groups: group -> (surface id, widget)
    /// placements, sorted by group for deterministic output.
    pub fn synchronized_widgets(&self) -> Vec<(String, Vec<(String, String)>)> {
        let mut groups: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for surface in &self.surfaces {
            for slot in &surface.widgets {
                if let Some(group) = &slot.sync_group {
                    groups
                        .entry(group.clone())
                        .or_default()
                        .push((surface.id.clone(), slot.widget.clone()));
                }
            }
        }
        groups.into_iter().collect()
    }

    /// Capture the current layers as a named scene.
    pub fn capture_scene(
        &mut self,
        id: &str,
        name: &str,
        canvas: Option<CanvasLayer>,
        material: Option<MaterialLayer>,
    ) -> Result<(), ValidationError> {
        if !is_slug(id) || !is_safe_text(name, 128) {
            return Err(ValidationError::new(
                "morph.scenes",
                "scene id must be a slug and name bounded safe text",
            ));
        }
        if self.scenes.iter().any(|scene| scene.id == id) {
            return Err(ValidationError::new(
                "morph.scenes",
                format!("duplicate scene id '{id}'"),
            ));
        }
        if self.scenes.len() >= MAX_SCENES {
            return Err(ValidationError::new(
                "morph.scenes",
                format!("at most {MAX_SCENES} scenes"),
            ));
        }
        self.scenes.push(Scene {
            id: id.to_string(),
            name: name.to_string(),
            canvas,
            material,
            surfaces: self.surfaces.clone(),
        });
        self.active_scene = Some(id.to_string());
        Ok(())
    }

    /// Apply a scene in one click: returns the layers to install
    /// and marks the scene active. Unknown id is an error, never a
    /// silent no-op.
    pub fn apply_scene(
        &mut self,
        id: &str,
    ) -> Result<(Option<CanvasLayer>, Option<MaterialLayer>), ValidationError> {
        let scene = self
            .scenes
            .iter()
            .find(|scene| scene.id == id)
            .cloned()
            .ok_or_else(|| {
                ValidationError::new("morph.activeScene", format!("unknown scene '{id}'"))
            })?;
        self.surfaces = scene.surfaces;
        self.active_scene = Some(scene.id);
        Ok((scene.canvas, scene.material))
    }

    /// Glass on/off toggle with exact restore. Turning glass off
    /// saves `current` and returns an opaque material (same motion,
    /// no blur/transparency); turning it back on returns the saved
    /// material exactly as it was. Returns the material to install
    /// and whether glass is now on.
    pub fn toggle_glass(&mut self, current: &MaterialLayer) -> (MaterialLayer, bool) {
        if let Some(saved) = self.glass_saved.take() {
            (saved, true)
        } else {
            self.glass_saved = Some(current.clone());
            let opaque = MaterialLayer {
                glass: GlassMaterial {
                    preset: GlassPreset::Custom,
                    opacity: 1.0,
                    blur: 0.0,
                    tint: current.glass.tint.clone(),
                    tint_strength: 1.0,
                    rim: 0.0,
                    noise: 0.0,
                    glow: 0.0,
                    radius: current.glass.radius,
                },
                motion: current.motion.clone(),
            };
            (opaque, false)
        }
    }
}

/// Built-in surface templates so a new rice starts with an island,
/// a bar card and a bento hub instead of a blank list.
pub fn surface_templates() -> Vec<MorphSurface> {
    vec![
        MorphSurface {
            id: "island".into(),
            kind: SurfaceKind::Island,
            label: "Island".into(),
            collapsed: MorphState {
                width: 180.0,
                height: 36.0,
                radius: 18.0,
            },
            expanded: MorphState {
                width: 420.0,
                height: 160.0,
                radius: 28.0,
            },
            trigger: MorphTrigger::Notification,
            monitor: None,
            widgets: vec![WidgetSlot {
                widget: "media".into(),
                sync_group: Some("media".into()),
            }],
        },
        MorphSurface {
            id: "bar-cards".into(),
            kind: SurfaceKind::BarCard,
            label: "Bar cards".into(),
            collapsed: MorphState {
                width: 640.0,
                height: 40.0,
                radius: 20.0,
            },
            expanded: MorphState {
                width: 640.0,
                height: 320.0,
                radius: 24.0,
            },
            trigger: MorphTrigger::Hover,
            monitor: None,
            widgets: vec![
                WidgetSlot {
                    widget: "clock".into(),
                    sync_group: None,
                },
                WidgetSlot {
                    widget: "weather".into(),
                    sync_group: None,
                },
            ],
        },
        MorphSurface {
            id: "bento-hub".into(),
            kind: SurfaceKind::BentoHub,
            label: "Bento hub".into(),
            collapsed: MorphState {
                width: 48.0,
                height: 48.0,
                radius: 24.0,
            },
            expanded: MorphState {
                width: 1200.0,
                height: 760.0,
                radius: 32.0,
            },
            trigger: MorphTrigger::Hotkey,
            monitor: None,
            widgets: vec![
                WidgetSlot {
                    widget: "media".into(),
                    sync_group: Some("media".into()),
                },
                WidgetSlot {
                    widget: "calendar".into(),
                    sync_group: None,
                },
                WidgetSlot {
                    widget: "sysmon".into(),
                    sync_group: None,
                },
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_validate_and_sync_media() {
        let layer = MorphLayer {
            surfaces: surface_templates(),
            ..Default::default()
        };
        assert!(layer.validate().is_empty(), "{:?}", layer.validate());
        let groups = layer.synchronized_widgets();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].0, "media");
        assert_eq!(groups[0].1.len(), 2);
    }

    #[test]
    fn sync_group_must_show_same_widget() {
        let mut layer = MorphLayer {
            surfaces: surface_templates(),
            ..Default::default()
        };
        layer.surfaces[2].widgets[0].widget = "clock".into();
        assert!(layer
            .validate()
            .iter()
            .any(|e| e.message.contains("same widget")));
    }

    #[test]
    fn glass_toggle_restores_exactly() {
        let mut layer = MorphLayer::default();
        let current = MaterialLayer::default();
        let (opaque, on) = layer.toggle_glass(&current);
        assert!(!on);
        assert_eq!(opaque.glass.opacity, 1.0);
        assert_eq!(opaque.glass.blur, 0.0);
        let (restored, on) = layer.toggle_glass(&opaque);
        assert!(on);
        assert_eq!(restored, current);
        assert!(layer.glass_saved.is_none());
    }

    #[test]
    fn scene_capture_and_apply_roundtrip() {
        let mut layer = MorphLayer {
            surfaces: surface_templates(),
            ..Default::default()
        };
        layer
            .capture_scene("focus", "Focus", None, Some(MaterialLayer::default()))
            .unwrap();
        layer.surfaces.clear();
        let (_, material) = layer.apply_scene("focus").unwrap();
        assert!(material.is_some());
        assert_eq!(layer.surfaces.len(), 3);
        assert_eq!(layer.active_scene.as_deref(), Some("focus"));
        assert!(layer.apply_scene("nope").is_err());
        assert!(layer.capture_scene("focus", "Again", None, None).is_err());
    }

    #[test]
    fn interpolate_clamps_and_mixes() {
        let a = MorphState {
            width: 100.0,
            height: 40.0,
            radius: 20.0,
        };
        let b = MorphState {
            width: 300.0,
            height: 140.0,
            radius: 30.0,
        };
        let mid = interpolate_state(a, b, 0.5);
        assert_eq!(mid.width, 200.0);
        assert_eq!(interpolate_state(a, b, 2.0).width, 300.0);
        assert_eq!(interpolate_state(a, b, f64::NAN).width, 100.0);
    }

    #[test]
    fn shrink_morph_and_bad_ids_rejected() {
        let mut layer = MorphLayer {
            surfaces: surface_templates(),
            ..Default::default()
        };
        layer.surfaces[0].expanded = MorphState {
            width: 10.0,
            height: 10.0,
            radius: 5.0,
        };
        layer.surfaces[1].id = "Bad Id!".into();
        let errors = layer.validate();
        assert!(errors.iter().any(|e| e.message.contains("smaller")));
        assert!(errors.iter().any(|e| e.path.ends_with(".id")));
    }
}
