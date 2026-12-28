# Canvas editor and glass material (Milestones S+T)

Prepared 2026-12-28 from Morena's link study
(`workspace/research_notes/scarlix-studio-modern/`). Copyleft
sources (Mandara, Kazahana, driftwm, Homepage, slab-kde,
sand-glass-night, OkShell, Licorice) are inspiration and format
only; no code or assets were copied into MIT Studio.

## S — Canvas editor

The **Canvas & Glass** section edits a simulated desktop
(1600×900 plate) on a zoomable canvas:

- Zoom to cursor (wheel), pan by dragging empty plate, fit,
  100 %, zoom to selection.
- Drag and resize bars, windows, widgets, islands and docks;
  snap to grid and to other elements' edges/centres with visible
  guides; lock, duplicate, remove, undo/redo.
- Semantic zoom: far away elements are cards, close up they show
  live values and dimensions.
- Free layout and bento layout (deterministic row packing).
- Minimap of the whole plate.
- The draft is kept in the browser profile only. It never
  touches the live desktop; sharing goes through a rice project,
  whose model now carries optional `canvas` and `material`
  layers (`crates/scarlix-core/src/canvas.rs`, `material.rs`).

**Honest limit:** editor zoom is not desktop zoom. Zooming live
windows needs a canvas compositor (driftwm/RediWM class). On
niri/Hyprland/Noctalia/Quickshell this design exports as layout,
a zoomable overview and widget scaling — never as a promise of
live window zoom. The driftwm target is Milestone X.

## T — Glass and motion tokens

Glass is a material, not an opacity slider. Tokens: opacity,
blur radius, tint + tint strength, rim light, noise, glow,
corner radius. Presets: milky glass, dark glass, Light Table
HUD, plus custom.

- Readability is checked with WCAG contrast of the composited
  glass over a light and a dark wallpaper; below AA (4.5:1) the
  editor says so and names the fix.
- Blur degradation: the tint is drawn by the shell, the blur is
  done by the compositor. A target without background blur keeps
  tint and rim only, and the editor marks the degradation
  instead of silently dropping it. Whether niri layer-shell
  background-effect works on hugox is **not yet verified** — the
  capability switch in the editor is a preview, not a detection.
- Motion tokens: named presets (calm, spring, snappy, none)
  with stiffness/damping/mass and duration, rendered as a CSS
  spring easing and previewed on the island element.
- Reduced motion forces duration 0. The gaming fallback turns
  blur and animation off together; the gaming preview shows the
  resolved material before anything is applied.

## Model

`RiceProject` gained two optional layers, so older rices
round-trip unchanged:

- `canvas`: `{ mode: free|bento, snapGrid, elements[] }` with
  element kind `bar|window|widget|island|dock`, rect, z, locked.
- `material`: `{ glass: {...}, motion: {...} }` with the token
  ranges validated in core and mirrored in
  `src/lib/materialLogic.js`.

Generation into Quickshell/Noctalia/Hyprland from these tokens
follows the capability matrix in later milestones (U/X); S+T
deliver the editor, the model and the degradation rules.

## Not verified live

- GUI verdict in real WebKitGTK (maximized window) — Morena's.
- Blur performance on Vega 11, niri background-effect support.
- Morph/island behaviour in a live shell session (Milestone U).
