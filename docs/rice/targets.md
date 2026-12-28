# Targets & degradation matrix (Milestone X)

One honest table for every export target: what it can really
do with a rice and how a feature degrades when it cannot.
Core: `crates/scarlix-core/src/targets.rs`
(`target_capabilities()`, `degradation_for(target, rice)`);
GUI: the **Targets** section; backend commands
`targets_matrix` / `targets_degradation`.

Support levels: `supported` (generated and verified),
`partial` (generated with a named limit), `unsupported`
(the target cannot do it; degradation is named), `unknown`
(format not verified yet; nothing is generated for that
cell). A missing cell would be a silent promise, so tests
pin the matrix shape: every target carries every capability
and every non-supported cell names its degradation.

## The zoom boundary

Editor zoom is not desktop zoom. Only a canvas compositor
zooms live windows — in Studio's target list that is
**driftwm** (plus the universal rice model, which
round-trips everything). On niri/Hyprland/Noctalia/
Quickshell and the rest, the canvas exports as layout and
overview intent; live windows do not zoom. The matrix says
so per target instead of promising zoom everywhere.

## New targets in X

- **driftwm** (canvas compositor, partial): config from the
  verified documented format only — canvas/zoom/snap,
  decorations, verified keybind actions, exact-matcher
  window rules, plain-name autostart. See
  `docs/adapters/driftwm-verification.md`.
- **Mandara** (shell, partial): TOML merge fragment —
  `[bars]`, `[style]`, `[typography]`, desktop widgets —
  from the verified documented format only. Theme seed
  serialization is undocumented and never guessed. See
  `docs/adapters/mandara-verification.md`.
- **niri minimize-to-toast** (opt-in): niri has no native
  minimize, so the niri export also carries a toast KDL
  fragment + python helper that toggles the focused window
  into a small floating card and back. Nothing is enabled
  until the user installs the script and adds the include
  line. Mechanism inspired by Rustnot/Noctaliafloating
  (MIT); Studio's own per-window implementation.

## Unverified

Live driftwm session, live Mandara rendering, toast
behaviour in a running niri session (window minimum sizes,
tiled restore position, Mod+M conflicts) and the GUI
verdict are owner-verified. No driftwm or Mandara version
is claimed tested.
