# Morph surfaces, Scenes and blueprints (Milestones U+V)

Implemented 2026-12-28. Editor intent as data, like the canvas
(S) and material (T) layers; nothing here touches the live
desktop. Live morph behaviour is verified in a session through
the HW runbook, never claimed from the editor.

## U — Morph surfaces, Scenes/Looks

Core: `crates/scarlix-core/src/morph.rs`, optional `morph` layer
in the rice JSON (older rices round-trip without it), schema in
`schemas/rice/rice-1.0.0.json` (`$defs/morph`).

- **Surfaces**: `island` (pill growing into a player/notification
  card), `bar-card` (bar unfolding into cards), `bento-hub`
  (fullscreen hub). Each has collapsed/expanded states
  (width/height/radius), a trigger (`hover`, `click`, `hotkey`,
  `notification`) and an optional monitor connector name.
  Validation refuses an expanded state smaller than collapsed in
  both dimensions, duplicate ids and unbounded text.
- **Synchronized widgets**: slots sharing a `syncGroup` show the
  same live widget on several surfaces (media in the island and
  the hub). Validation refuses a group naming two different
  widgets, so synchronized surfaces cannot drift apart.
- **Scenes/Looks**: named one-click snapshots of canvas +
  material + surfaces (`capture_scene` / `apply_scene`). Unknown
  scene ids are errors, never silent no-ops.
- **Glass toggle**: turning glass off saves the current material
  in the layer and installs an opaque one; turning it back on
  restores the saved material exactly.
- Templates ship an island, bar cards and a bento hub with the
  media widget synchronized between island and hub.
- GUI: **Morph & Blueprint** section — surface picker, animated
  expand/collapse preview with scrub slider, sync group list with
  conflict flagging, scene capture/apply, glass toggle. SK/EN.

Adapters generate surfaces they can render (primarily the
Quickshell shell); Noctalia morph support depends on its API and
is not claimed. Generation into shells is follow-up work tied to
live-session verification.

## V — Wallpaper blueprint

Core: `crates/scarlix-core/src/blueprint.rs`.

- **OKLab palette**: `palette_from_samples` runs deterministic
  weighted k-means in OKLab (perceptual colour space), seeded by
  farthest-point sampling — the same wallpaper always yields the
  same palette, darkest first. Locked colours are returned first
  and unchanged, and do not attract a duplicate cluster.
- **Blueprint package**: `scarlix.blueprint` 1.0.0 — name,
  author, credits, wallpaper display name, palette with locked
  flags, optional material, per-resolution canvas variants
  (`variant_for` picks the closest). Pure data: validation
  rejects URLs, paths and shell characters in every text field;
  there are no post-apply scripts.
- **Isolated preview + diff**: `blueprint_diff` lists palette and
  material changes against the current state without changing
  anything; roles the user marked as overrides are flagged
  protected. `apply_blueprint` preserves every override exactly.
- GUI: sample sets (violet/ember/forest), generated swatches,
  lock-accent and protect-override toggles, diff list, apply.

## Honest limits

- Morph animation, island behaviour and hub rendering in a live
  shell are unverified until the runbook session; the editor
  preview is a simulation.
- Blueprint sample sets in the GUI are built-in examples; feeding
  real wallpaper pixels uses the existing image palette pipeline
  (Milestone J) and is wired as follow-up.
- Sharing blueprints through the signed registry (Milestone 9)
  is possible by format but not yet connected in the GUI.
