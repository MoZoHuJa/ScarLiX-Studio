//! Free-canvas layout layer (Milestone S): desktop elements placed
//! on a reference plate, either freely or packed as bento rows.
//!
//! The canvas is editor intent only, like the rest of the rice
//! model: coordinates are logical pixels on the rice plate, kinds
//! are generic (`bar`, `window`, `widget`, `island`, `dock`) and
//! adapters decide what they can render. Nothing here knows a
//! target's file syntax, and an element carries no command, path or
//! URL — a label is bounded safe text.
//!
//! The snapping, semantic-zoom and bento-packing helpers are pure
//! functions so the editor, tests and adapters share one behaviour.

use serde::{Deserialize, Serialize};

use crate::validate::{is_safe_text, ValidationError};

/// Hard cap on canvas elements (a desktop layout, not a scene graph).
pub const MAX_CANVAS_ELEMENTS: usize = 256;

/// How the editor arranges canvas elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CanvasMode {
    /// Elements keep the positions the user gave them.
    Free,
    /// Elements are packed into deterministic rows (`bento_pack`).
    Bento,
}

impl CanvasMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            CanvasMode::Free => "free",
            CanvasMode::Bento => "bento",
        }
    }
}

/// Generic kind of a canvas element. Adapters map kinds to their
/// verified surfaces and refuse what they cannot render.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CanvasElementKind {
    Bar,
    Window,
    Widget,
    Island,
    Dock,
}

impl CanvasElementKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            CanvasElementKind::Bar => "bar",
            CanvasElementKind::Window => "window",
            CanvasElementKind::Widget => "widget",
            CanvasElementKind::Island => "island",
            CanvasElementKind::Dock => "dock",
        }
    }
}

/// One element on the canvas plate. `x`/`y` are the top-left corner
/// in logical pixels relative to the plate origin; `z` orders
/// overlapping elements (higher draws above).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasElement {
    /// Unique instance id inside the canvas (editor identity).
    pub id: String,
    pub kind: CanvasElementKind,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub z: i32,
    /// Locked elements are not moved by editor gestures.
    #[serde(default)]
    pub locked: bool,
}

impl CanvasElement {
    pub fn rect(&self) -> Rect {
        Rect {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }
}

/// The canvas layer of a rice. Optional in the rice JSON: rices
/// written before Milestone S have no canvas and round-trip without
/// one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasLayer {
    pub mode: CanvasMode,
    /// Grid step in logical pixels; `0` disables grid snapping,
    /// otherwise `1..=128`.
    pub snap_grid: f64,
    #[serde(default)]
    pub elements: Vec<CanvasElement>,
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

fn check_range(errors: &mut Vec<ValidationError>, label: String, value: f64, min: f64, max: f64) {
    if !value.is_finite() || value < min || value > max {
        errors.push(ValidationError::new(
            label,
            format!("must be a number in [{min}, {max}], got {value}"),
        ));
    }
}

impl CanvasLayer {
    /// Semantic validation mirroring the JSON Schema, with paths
    /// rooted at `canvas`. Empty = valid.
    pub fn validate(&self) -> Vec<ValidationError> {
        self.validate_at("canvas")
    }

    pub(crate) fn validate_at(&self, prefix: &str) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        // 0 = off; a fractional step below one pixel is not a grid.
        if !self.snap_grid.is_finite()
            || !(self.snap_grid == 0.0 || (1.0..=128.0).contains(&self.snap_grid))
        {
            errors.push(ValidationError::new(
                format!("{prefix}.snapGrid"),
                format!(
                    "must be 0 (off) or a number in [1, 128], got {}",
                    self.snap_grid
                ),
            ));
        }
        if self.elements.len() > MAX_CANVAS_ELEMENTS {
            errors.push(ValidationError::new(
                format!("{prefix}.elements"),
                format!(
                    "at most {MAX_CANVAS_ELEMENTS} entries allowed, got {}",
                    self.elements.len()
                ),
            ));
        }
        let mut ids: Vec<&str> = Vec::new();
        for (i, element) in self.elements.iter().enumerate() {
            let at = format!("{prefix}.elements[{i}]");
            if !is_slug(&element.id) {
                errors.push(ValidationError::new(
                    format!("{at}.id"),
                    format!("invalid element id {:?}", element.id),
                ));
            }
            if ids.contains(&element.id.as_str()) {
                errors.push(ValidationError::new(
                    format!("{at}.id"),
                    format!("duplicate element id {:?}", element.id),
                ));
            }
            ids.push(&element.id);
            if !is_safe_text(&element.label, 128) {
                errors.push(ValidationError::new(
                    format!("{at}.label"),
                    "required, bounded, no control characters",
                ));
            }
            check_range(&mut errors, format!("{at}.x"), element.x, -16384.0, 16384.0);
            check_range(&mut errors, format!("{at}.y"), element.y, -16384.0, 16384.0);
            check_range(
                &mut errors,
                format!("{at}.width"),
                element.width,
                24.0,
                16384.0,
            );
            check_range(
                &mut errors,
                format!("{at}.height"),
                element.height,
                24.0,
                16384.0,
            );
        }
        errors
    }
}

/// Axis-aligned rectangle in logical pixels (top-left + size).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn center_x(&self) -> f64 {
        self.x + self.width / 2.0
    }

    pub fn center_y(&self) -> f64 {
        self.y + self.height / 2.0
    }
}

/// Orientation of a snap guide line shown by the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GuideOrientation {
    /// A vertical line at `position` on the x axis.
    Vertical,
    /// A horizontal line at `position` on the y axis.
    Horizontal,
}

/// One alignment guide produced by snapping.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Guide {
    pub orientation: GuideOrientation,
    pub position: f64,
}

/// How much detail the editor shows at a zoom scale: far out only
/// silhouettes and labels (`Overview`), near 1:1 the normal editing
/// chrome (`Normal`), zoomed in fine handles and values (`Detail`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SemanticZoom {
    Overview,
    Normal,
    Detail,
}

/// Semantic zoom level for a canvas scale factor. `Overview` below
/// 0.55, `Detail` above 1.6, `Normal` in between (boundaries
/// included). A non-finite scale is treated as `Normal`.
pub fn semantic_zoom(scale: f64) -> SemanticZoom {
    if !scale.is_finite() {
        SemanticZoom::Normal
    } else if scale < 0.55 {
        SemanticZoom::Overview
    } else if scale > 1.6 {
        SemanticZoom::Detail
    } else {
        SemanticZoom::Normal
    }
}

/// Snap one coordinate to the nearest guide line or grid multiple.
///
/// Guide lines win over the grid. A candidate only applies when it
/// is within `threshold` of `value`; `grid <= 0` disables grid
/// snapping. Returns the (possibly unchanged) value and the guide
/// line it snapped to, if any. Non-finite input never snaps.
pub fn snap_value(value: f64, grid: f64, guides: &[f64], threshold: f64) -> (f64, Option<f64>) {
    if !value.is_finite() || !threshold.is_finite() || threshold < 0.0 {
        return (value, None);
    }
    let mut best_guide: Option<f64> = None;
    let mut best_distance = f64::INFINITY;
    for guide in guides {
        if !guide.is_finite() {
            continue;
        }
        let distance = (guide - value).abs();
        if distance <= threshold && distance < best_distance {
            best_distance = distance;
            best_guide = Some(*guide);
        }
    }
    if let Some(guide) = best_guide {
        return (guide, Some(guide));
    }
    if grid.is_finite() && grid > 0.0 {
        let snapped = (value / grid).round() * grid;
        if (snapped - value).abs() <= threshold {
            return (snapped, None);
        }
    }
    (value, None)
}

/// Best snap delta along one axis: the rect's start, center and end
/// anchors against other elements' lines and grid multiples.
/// Returns the delta to add to the position and the guide line used,
/// if the winning candidate was a guide. Guides beat the grid on a
/// tie; iteration order is fixed, so the result is deterministic.
fn snap_axis(
    position: f64,
    size: f64,
    lines: &[f64],
    grid: f64,
    threshold: f64,
) -> (f64, Option<f64>) {
    // (delta, guide line) — `None` guide means a grid candidate.
    let mut best: Option<(f64, Option<f64>)> = None;
    let mut consider = |delta: f64, guide: Option<f64>| {
        if !delta.is_finite() || delta.abs() > threshold {
            return;
        }
        let better = match &best {
            None => true,
            Some((best_delta, best_guide)) => {
                delta.abs() < best_delta.abs() - 1e-9
                    || ((delta.abs() - best_delta.abs()).abs() <= 1e-9
                        && guide.is_some()
                        && best_guide.is_none())
            }
        };
        if better {
            best = Some((delta, guide));
        }
    };
    for anchor in [position, position + size / 2.0, position + size] {
        for line in lines {
            if line.is_finite() {
                consider(line - anchor, Some(*line));
            }
        }
        if grid.is_finite() && grid > 0.0 {
            let snapped = (anchor / grid).round() * grid;
            consider(snapped - anchor, None);
        }
    }
    best.unwrap_or((0.0, None))
}

/// Snap a rectangle's edges and centers to other rectangles' edges
/// and centers, or to the grid when no guide is near. The size is
/// preserved; only the position moves, independently per axis.
/// Returns the snapped rect and the guide lines to display (at most
/// one vertical and one horizontal). A non-finite rect or threshold
/// never snaps.
pub fn snap_rect(rect: Rect, others: &[Rect], grid: f64, threshold: f64) -> (Rect, Vec<Guide>) {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || !threshold.is_finite()
        || threshold < 0.0
    {
        return (rect, Vec::new());
    }
    let x_lines: Vec<f64> = others
        .iter()
        .flat_map(|o| [o.x, o.center_x(), o.right()])
        .collect();
    let y_lines: Vec<f64> = others
        .iter()
        .flat_map(|o| [o.y, o.center_y(), o.bottom()])
        .collect();
    let (dx, x_guide) = snap_axis(rect.x, rect.width, &x_lines, grid, threshold);
    let (dy, y_guide) = snap_axis(rect.y, rect.height, &y_lines, grid, threshold);
    let mut guides = Vec::new();
    if let Some(position) = x_guide {
        guides.push(Guide {
            orientation: GuideOrientation::Vertical,
            position,
        });
    }
    if let Some(position) = y_guide {
        guides.push(Guide {
            orientation: GuideOrientation::Horizontal,
            position,
        });
    }
    (
        Rect {
            x: rect.x + dx,
            y: rect.y + dy,
            ..rect
        },
        guides,
    )
}

/// Clamp a rectangle fully inside a plate of `plate_width` ×
/// `plate_height`: an oversized rect shrinks to the plate, then the
/// position is clamped so no edge leaves the plate. An invalid
/// (non-finite or non-positive) plate returns the rect unchanged.
pub fn clamp_to_plate(rect: Rect, plate_width: f64, plate_height: f64) -> Rect {
    if !plate_width.is_finite()
        || !plate_height.is_finite()
        || plate_width <= 0.0
        || plate_height <= 0.0
    {
        return rect;
    }
    let width = rect.width.clamp(0.0, plate_width);
    let height = rect.height.clamp(0.0, plate_height);
    Rect {
        x: rect.x.clamp(0.0, plate_width - width),
        y: rect.y.clamp(0.0, plate_height - height),
        width,
        height,
    }
}

/// Pack elements into bento rows on a plate, deterministically and
/// in the given order: left to right, wrapping to a new row when
/// the next element no longer fits. `gap` is both the spacing
/// between elements and the padding around the packed area; each
/// row is as tall as its tallest element. An element wider than
/// the inner plate width is clamped to it; heights and all other
/// fields (id, kind, label, z, locked) are preserved. Rows may
/// extend past the plate height — packing never drops an element.
/// An invalid plate returns the elements unchanged.
pub fn bento_pack(
    elements: &[CanvasElement],
    plate_width: f64,
    plate_height: f64,
    gap: f64,
) -> Vec<CanvasElement> {
    if !plate_width.is_finite()
        || !plate_height.is_finite()
        || plate_width <= 0.0
        || plate_height <= 0.0
    {
        return elements.to_vec();
    }
    let gap = if gap.is_finite() { gap.max(0.0) } else { 0.0 };
    let inner_width = (plate_width - 2.0 * gap).max(0.0);
    let right_edge = gap + inner_width;
    let mut packed = Vec::with_capacity(elements.len());
    let mut cursor_x = gap;
    let mut cursor_y = gap;
    let mut row_height = 0.0_f64;
    for element in elements {
        let mut next = element.clone();
        if next.width.is_finite() && inner_width > 0.0 {
            next.width = next.width.clamp(0.0, inner_width);
        }
        // Wrap when the element does not fit and the row is not empty.
        if cursor_x > gap && cursor_x + next.width > right_edge + 1e-9 {
            cursor_x = gap;
            cursor_y += row_height + gap;
            row_height = 0.0;
        }
        next.x = cursor_x;
        next.y = cursor_y;
        cursor_x += next.width + gap;
        if next.height.is_finite() {
            row_height = row_height.max(next.height);
        }
        packed.push(next);
    }
    packed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(id: &str, x: f64, y: f64, width: f64, height: f64) -> CanvasElement {
        CanvasElement {
            id: id.into(),
            kind: CanvasElementKind::Widget,
            label: id.into(),
            x,
            y,
            width,
            height,
            z: 0,
            locked: false,
        }
    }

    fn layer(elements: Vec<CanvasElement>) -> CanvasLayer {
        CanvasLayer {
            mode: CanvasMode::Free,
            snap_grid: 8.0,
            elements,
        }
    }

    #[test]
    fn valid_layer_passes_and_json_is_camel_case() {
        let canvas = layer(vec![element("clock-main", 16.0, 16.0, 240.0, 120.0)]);
        assert_eq!(canvas.validate(), vec![]);
        let json = serde_json::to_string(&canvas).unwrap();
        assert!(json.contains("\"snapGrid\":8.0"), "{json}");
        assert!(json.contains("\"mode\":\"free\""), "{json}");
        assert!(json.contains("\"kind\":\"widget\""), "{json}");
        let round: CanvasLayer = serde_json::from_str(&json).unwrap();
        assert_eq!(round, canvas);
        // locked/z default when absent.
        let minimal: CanvasElement = serde_json::from_str(
            r#"{"id":"dock","kind":"dock","label":"Dock","x":0,"y":800,"width":600,"height":64}"#,
        )
        .unwrap();
        assert_eq!(minimal.z, 0);
        assert!(!minimal.locked);
    }

    #[test]
    fn validation_rejects_duplicates_ranges_and_bad_labels() {
        let mut canvas = layer(vec![
            element("clock", 0.0, 0.0, 100.0, 100.0),
            element("clock", 20000.0, -20000.0, 10.0, 20000.0),
        ]);
        canvas.snap_grid = 0.5;
        canvas.elements[1].label = "bad\nlabel".into();
        let errors = canvas.validate();
        let paths: Vec<&str> = errors.iter().map(|e| e.path.as_str()).collect();
        for expected in [
            "canvas.snapGrid",
            "canvas.elements[1].id",
            "canvas.elements[1].label",
            "canvas.elements[1].x",
            "canvas.elements[1].y",
            "canvas.elements[1].width",
            "canvas.elements[1].height",
        ] {
            assert!(paths.contains(&expected), "{expected} in {paths:?}");
        }
        // snapGrid boundaries: 0 (off), 1 and 128 are valid, 129 is not.
        for (grid, ok) in [(0.0, true), (1.0, true), (128.0, true), (129.0, false)] {
            let mut canvas = layer(vec![]);
            canvas.snap_grid = grid;
            assert_eq!(canvas.validate().is_empty(), ok, "grid {grid}");
        }
        // Element count cap.
        let many: Vec<CanvasElement> = (0..=MAX_CANVAS_ELEMENTS)
            .map(|i| element(&format!("el-{i}"), 0.0, 0.0, 24.0, 24.0))
            .collect();
        let errors = layer(many).validate();
        assert!(errors.iter().any(|e| e.path == "canvas.elements"));
        // Invalid slug id.
        let errors = layer(vec![element("Bad Id", 0.0, 0.0, 24.0, 24.0)]).validate();
        assert!(errors.iter().any(|e| e.path == "canvas.elements[0].id"));
    }

    #[test]
    fn semantic_zoom_thresholds() {
        assert_eq!(semantic_zoom(0.2), SemanticZoom::Overview);
        assert_eq!(semantic_zoom(0.54), SemanticZoom::Overview);
        assert_eq!(semantic_zoom(0.55), SemanticZoom::Normal);
        assert_eq!(semantic_zoom(1.0), SemanticZoom::Normal);
        assert_eq!(semantic_zoom(1.6), SemanticZoom::Normal);
        assert_eq!(semantic_zoom(1.61), SemanticZoom::Detail);
        assert_eq!(semantic_zoom(f64::NAN), SemanticZoom::Normal);
    }

    #[test]
    fn snap_value_prefers_guides_then_grid_within_threshold() {
        // Guide within threshold wins over the grid.
        assert_eq!(snap_value(103.0, 8.0, &[100.0], 6.0), (100.0, Some(100.0)));
        // No guide near: grid multiple within threshold.
        assert_eq!(snap_value(103.0, 8.0, &[200.0], 6.0), (104.0, None));
        // Grid candidate beyond threshold: unchanged.
        assert_eq!(snap_value(101.0, 8.0, &[], 2.0), (101.0, None));
        // Grid off, no guides: unchanged.
        assert_eq!(snap_value(103.0, 0.0, &[], 6.0), (103.0, None));
        // Nearest guide wins.
        assert_eq!(
            snap_value(103.0, 0.0, &[90.0, 105.0], 20.0),
            (105.0, Some(105.0))
        );
    }

    #[test]
    fn snap_rect_aligns_edges_and_centers() {
        let other = Rect {
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 100.0,
        };
        // Left edge 3px from the other's left edge, top edge 2px
        // from the other's top edge.
        let moving = Rect {
            x: 103.0,
            y: 98.0,
            width: 80.0,
            height: 40.0,
        };
        let (snapped, guides) = snap_rect(moving, &[other], 0.0, 6.0);
        assert_eq!(snapped.x, 100.0);
        assert_eq!(snapped.y, 100.0);
        assert_eq!(snapped.width, 80.0);
        assert_eq!(
            guides,
            vec![
                Guide {
                    orientation: GuideOrientation::Vertical,
                    position: 100.0
                },
                Guide {
                    orientation: GuideOrientation::Horizontal,
                    position: 100.0
                },
            ]
        );
        // Center alignment: moving center 203 -> other center 200.
        let moving = Rect {
            x: 163.0,
            y: 400.0,
            width: 80.0,
            height: 40.0,
        };
        let (snapped, guides) = snap_rect(moving, &[other], 0.0, 6.0);
        assert_eq!(snapped.center_x(), 200.0);
        assert_eq!(guides.len(), 1);
        // Nothing within threshold and no grid: unchanged, no guides.
        let far = Rect {
            x: 500.0,
            y: 500.0,
            width: 80.0,
            height: 40.0,
        };
        let (snapped, guides) = snap_rect(far, &[other], 0.0, 6.0);
        assert_eq!(snapped, far);
        assert!(guides.is_empty());
        // Grid-only snap produces no guide lines.
        let (snapped, guides) = snap_rect(
            Rect {
                x: 103.0,
                y: 51.0,
                width: 80.0,
                height: 48.0,
            },
            &[],
            8.0,
            6.0,
        );
        assert_eq!((snapped.x, snapped.y), (104.0, 48.0));
        assert!(guides.is_empty());
    }

    #[test]
    fn clamp_to_plate_keeps_rect_inside() {
        let plate = (1600.0, 900.0);
        let inside = Rect {
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 100.0,
        };
        assert_eq!(clamp_to_plate(inside, plate.0, plate.1), inside);
        let clamped = clamp_to_plate(
            Rect {
                x: -50.0,
                y: 850.0,
                width: 200.0,
                height: 100.0,
            },
            plate.0,
            plate.1,
        );
        assert_eq!((clamped.x, clamped.y), (0.0, 800.0));
        let oversized = clamp_to_plate(
            Rect {
                x: 10.0,
                y: 10.0,
                width: 2000.0,
                height: 100.0,
            },
            plate.0,
            plate.1,
        );
        assert_eq!((oversized.x, oversized.width), (0.0, 1600.0));
    }

    #[test]
    fn bento_pack_wraps_rows_deterministically_and_preserves_identity() {
        let mut a = element("a", 999.0, 999.0, 300.0, 100.0);
        a.z = 3;
        a.locked = true;
        let elements = vec![
            a,
            element("b", 0.0, 0.0, 300.0, 140.0),
            element("c", 0.0, 0.0, 300.0, 80.0),
            element("d", 0.0, 0.0, 2000.0, 60.0),
        ];
        // Plate 1000 wide, gap 10: inner width 980.
        // Row 1: a(10) b(320), c would end at 930+... 630+300=930 fits.
        let packed = bento_pack(&elements, 1000.0, 900.0, 10.0);
        let positions: Vec<(&str, f64, f64)> =
            packed.iter().map(|e| (e.id.as_str(), e.x, e.y)).collect();
        assert_eq!(
            positions,
            vec![
                ("a", 10.0, 10.0),
                ("b", 320.0, 10.0),
                ("c", 630.0, 10.0),
                // d is wider than the inner width: clamped, own row
                // below row 1 (height 140).
                ("d", 10.0, 160.0),
            ]
        );
        assert_eq!(packed[3].width, 980.0);
        assert_eq!(packed[0].z, 3);
        assert!(packed[0].locked);
        assert_eq!(packed[0].label, "a");
        // Deterministic: same input, same output.
        assert_eq!(packed, bento_pack(&elements, 1000.0, 900.0, 10.0));
        // Empty input packs to empty.
        assert!(bento_pack(&[], 1000.0, 900.0, 10.0).is_empty());
    }

    #[test]
    fn rice_round_trips_without_and_with_canvas() {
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

        // With a canvas: present, valid, round-trip exact.
        let mut with_canvas = rice.clone();
        with_canvas.canvas = Some(CanvasLayer {
            mode: CanvasMode::Bento,
            snap_grid: 8.0,
            elements: vec![element("clock-main", 16.0, 16.0, 240.0, 120.0)],
        });
        assert_eq!(with_canvas.validate(), vec![]);
        let json = canonical_rice_json(&with_canvas);
        assert!(json.contains("\"canvas\":"), "{json}");
        assert_eq!(RiceProject::from_json(&json).unwrap(), with_canvas);

        // An invalid canvas surfaces through rice validation.
        let mut invalid = rice;
        invalid.canvas = Some(layer(vec![
            element("dup", 0.0, 0.0, 100.0, 100.0),
            element("dup", 0.0, 0.0, 100.0, 100.0),
        ]));
        assert!(invalid
            .validate()
            .iter()
            .any(|e| e.path == "canvas.elements[1].id"));
    }
}
