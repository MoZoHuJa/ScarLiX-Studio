# Display Profiles / Display Deck (Milestone M5)

Model: `crates/scarlix-core/src/display.rs`; niri rendering:
`crates/scarlix-adapter-noctalia/src/niri_overlay.rs`; UI:
`src/lib/DisplayDeck.svelte` with pure geometry in
`src/lib/displayLogic.js` (mirrors the core, node-tested).

- Canvas with draggable monitors, edge snapping (24 logical px),
  live collision highlighting, Identify (numbers on the canvas),
  Center/Reset, and a per-output panel: enabled, resolution,
  refresh, scale, rotation, position, VRR.
- Validation: at least one output stays enabled (turning every
  display off is refused), sane mode/refresh/scale bounds, mode
  must be in the available list when known, VRR refused when the
  output does not support it, overlaps rejected.
- Diff + risk: mode/scale/transform/enabled changes are risky and
  require the auto-revert guard (confirm within the timeout or the
  previous profile is restored; timeout clamped 5–120 s).
  Position/VRR-only changes are not risky.
- Outputs: persistent KDL export and the exact temporary
  `niri msg output` argv plan, both from verified interfaces
  (`docs/adapters/niri-verification.md`).
- Honest unknowns: live output discovery (`niri msg outputs`
  JSON unverified without a live instance) and Identify on real
  outputs. Display Deck therefore edits sample/manual profiles and
  APPLY validates the plan, demonstrates the auto-revert guard and
  shows the export — it does not change real displays. Wiring a
  guarded real apply is a follow-up after owner verification of
  the discovery format in his session.
