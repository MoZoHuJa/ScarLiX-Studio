# Desktop Modes (Milestone M1)

Gaming / Focus / Presentation profiles
(`crates/scarlix-core/src/modes.rs`, UI `src/lib/ModeStudio.svelte`).

## Semantics

- A mode is intent: animations, gaps, notification policy, shell
  visibility, plus explicit process actions the user added.
- **Freeze vs stop.** Freeze (SIGSTOP) pauses a process; leaving
  the mode thaws it (SIGCONT) exactly where it paused — nothing is
  lost. Stop (SIGTERM) ends it; unsaved state may be lost and
  Studio cannot restart it. Every plan spells out which applies.
  SIGKILL is never sent; processes are addressed by exact PID only,
  never by name.
- **Safe defaults.** Built-in modes carry no process actions.
  Entering needs explicit confirmation; each stop needs its own
  per-PID confirmation. Dry-run is the default guard.
- **Clean teardown.** Leaving reverses entering in reverse order:
  thaw frozen PIDs, empty the overlay file, clear recorded state.
  Teardown continues past failures (e.g. a frozen PID that exited)
  and reports them.
- **Overlay technique.** Compositor effects go into Studio's own
  `scarlix-overlay.kdl`, included by one manually added line
  (`include optional=true "scarlix-overlay.kdl"`, verified — see
  `docs/adapters/niri-verification.md`). Studio writes the overlay
  through the transactional pipeline (backup + undo, ADR-006); the
  user's main config is never edited.
- Notification suppression and shell visibility are intent with
  binding `unknown` until a vendor binding is verified; plans list
  them as not executed.

Tests use a mock process control; no test signals a real process.
Live mode entry in the owner's session is not yet verified.
