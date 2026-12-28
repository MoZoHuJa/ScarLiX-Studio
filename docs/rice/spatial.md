# Spatial desktop runtime (Milestone Y)

Zoomable overview overlay, per-workspace ambience and topic
spaces, pins, and a shader wallpaper that reacts and then
sleeps. Core model: `crates/scarlix-core/src/spatial.rs`; GUI
section **Spatial / Priestorová plocha**; rice layer `spatial`
(absent in older rices, which round-trip unchanged).

## Honest boundary

The overview zooms workspace/window **cards**, not live windows.
Live-window zoom needs a canvas compositor — that is the driftwm
target from Milestone X. On niri/Hyprland/Noctalia/Quickshell
the spatial layer exports an overview overlay, ambience intent
and a shader description; every degradation is named in the
export warnings. The cube layout is a visual overview metaphor
only, never a binding to a compositor fork.

## Model

- **Overview**: trigger (shortcut / hot corner / edge swipe /
  launcher), layout (canvas / grid / cube-visual), zoom range
  with semantic levels (cards → titles → live values), search,
  window cap, animation budget. Reduced motion always wins:
  instant cut instead of a zoom flight.
- **Topic spaces**: one workspace as a place — ambience (accent,
  wallpaper tint + strength, colour temperature 2700–6500 K,
  inactive dim), topic label (a label, never a URL or path to
  open) and plain app names only, never command lines.
- **Pins**: a widget pinned to the canvas (moves/zooms with the
  overview) or to the screen (fixed HUD), optionally per space.
- **Shader wallpaper**: kind (gradient / aurora / rain / grid),
  reaction (pointer / time / audio with explicit opt-in), fps
  cap ≤ 60, mandatory sleep-after-idle budget, resolution scale
  for iGPU cost. Validation rejects an always-animating shader.

## Power contract: 0 frames at rest

`shader_state` is a pure function with a fixed order: off
(kind none, locked PC, gaming mode) → static (reduced motion)
→ sleeping (idle past the budget) → active. Effective fps is
exactly 0 unless active. The GUI preview stops animating under
the same conditions the real wallpaper would sleep.

## Export

Deterministic, pure data, nothing applied automatically:

- `quickshell/scarlix-overview.qml` — overview overlay skeleton
  with zoom range and space cards.
- `spatial/spaces.json` — `scarlix.spatial` 1.0.0 layer.
- `spatial/wallpaper.frag` — generated fragment shader with the
  host sleep contract in its header.
- `spatial/README.md` — what each file is and is not.

Tauri commands: `spatial_default`, `spatial_validate`,
`spatial_export_plan`.

## Unverified (hardware gate)

Live overview flight and shader cost on Vega 11, motion comfort
/ motion sickness, real Quickshell overlay behaviour in session,
ambience application per workspace on niri/Hyprland, and
Morena's visual verdict. None of that is claimed by the model,
the export, or the tests.
