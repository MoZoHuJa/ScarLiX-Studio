# Shell switching and profiles (Milestone L)

## L1 — Shell switching (`scarlix-core::shell`, ADR-007)

Shells are data (`ShellDescriptor`: runtime kind, verified start
argv, stop strategy, readiness probe, shell-agnostic action
bindings with verified flags + sources), supplied by adapters:
Noctalia, Caelestia, DMS. Switching is dry-run by default, needs an
explicit guard confirmation to stop the running shell, only ever
signals the exact PID Studio recorded, holds a lockfile during the
switch, probes readiness, and rolls back automatically (stop target,
restart + re-probe previous) when readiness fails. The picker UI
themes its target preview from the project tokens and shows a split
now/target comparison with large controls.

## L2 — Second adapters + support matrix

Caelestia: sparse `shell.json` export (verified keys only) plus
optional per-monitor override; colors `unknown` (dynamic upstream),
no version tested. DMS: runtime/IPC descriptor only; settings export
refused as `unknown` until verified on a real install. The SDK
provides the capability × adapter support matrix and the multi-shell
plugin core assessment (one universal plugin, per-shell verdicts).

## L3 — Profile composition (`scarlix-core::profile`)

Layers contribute to one domain (appearance, bar, launcher,
notifications, keybinds, wallpaper, widgets, plugins, session);
composition is per domain/key with priority, provenance and reported
same-priority conflicts. Aspects group layers, bundles group
aspects. User keybinds bind chords to shell-agnostic actions, always
win over theme/shell defaults, and are provably untouched by an
appearance change. Writing a composed profile goes through the
transactional export pipeline; foreign live configs are never
rewritten.
