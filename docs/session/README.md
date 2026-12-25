# Session as a Product — proposal only (Milestone M6, outlook)

**Status: design proposal, not implemented.** Nothing in this
document exists in code. It is recorded so the decision, when the
owner makes it, starts from an honest scope. Implementing it would
exceed Milestone M; it needs its own milestone and owner approval.

## Idea

Generate a complete, installable desktop session as a Studio
package: an XDG session entry (`.desktop` in
`share/wayland-sessions`), a launcher, the shell + compositor
configuration rendered by adapters, user services (systemd user
units where available), and portal routing configuration — so a
theme/profile stops being "files to copy" and becomes "a session
you can pick at the login screen".

## Principles if built

- **Init-agnostic.** systemd user units are one backend; the
  generated package must also work with a plain session script
  fallback. No hard dependency on one init.
- **Generated, inspectable, reversible.** Every file is produced by
  the existing plan/apply + transaction pipeline (ADR-004/006),
  with a manifest, doctor and uninstall that restores the previous
  state. The session package never edits the user's existing
  session entries.
- **Honest footprint.** Measure and report what the session
  actually costs (processes, RSS, startup time) instead of
  claiming lightness; compare against the user's current session
  only with their consent.
- **Verified interfaces only.** Session entry format, portal
  config (`xdg-desktop-portal` `portals.conf`) and compositor
  startup must be verified from official docs/installed packages
  before code, per project rules. Portal routing in particular is
  easy to get subtly wrong (screen sharing, file chooser).
- **No lock-in.** The session is a package like any other: it can
  be exported, shared (license permitting), and removed without
  Studio.

## Open questions for the owner

1. Which compositor/shell combinations first (niri+Noctalia only,
   or also the L2 adapters)?
2. System-wide session entry (needs admin install) or per-user
   only (`~/.local/share/wayland-sessions` — display-manager
   support varies and must be verified)?
3. Is footprint measurement in scope, or is the session package
   enough for a first slice?
