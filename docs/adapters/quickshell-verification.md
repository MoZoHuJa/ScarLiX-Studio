# Quickshell own-shell generator — verification evidence

Date: 2026-12-25 (Milestone R). Installed runtime on the
development machine: `noctalia-qs 0.0.12-2` (LGPL-3.0-only,
"Custom fork of Quickshell powering Noctalia Shell"), providing
`qs`/`quickshell`. Quickshell is an external runtime dependency;
Studio generates its own QML templates and neither bundles nor
links Quickshell. No third-party QML is copied.

Verified from the installed package:

- `quickshell --help`: configurations are named directories
  `<xdg config>/quickshell/<name>/shell.qml`, run with
  `qs -c <name>`; `qs -p <path>` runs a config folder/file
  directly; `-d` daemonizes, `-n` refuses duplicates.
- QML type info under `/usr/lib/qt6/qml/Quickshell/`:
  `ShellRoot`, `Variants`, `DesktopEntries` (`applications`,
  `byId`, `heuristicLookup`), `DesktopEntry` (`name`, `icon`,
  `execute()`), `PanelWindow` interface (anchors, implicit size,
  color, screen), and
  `Quickshell.Services.Notifications.NotificationServer`
  (`onNotification`, `keepOnReload`, `trackedNotifications`;
  notification `summary`, `body`, `appName`, `tracked`,
  `dismiss()`).
- Offline experiment: a probe `shell.qml` using exactly the
  generated constructs (ShellRoot, Variants over
  `Quickshell.screens`, PanelWindow bar, DesktopEntries launcher
  list, NotificationServer popups) passes
  `/usr/lib/qt6/bin/qmllint -I /usr/lib/qt6/qml` with exit 0. The
  only warnings are the known `PanelWindow is not creatable`
  interface warning (the concrete window type comes from the
  runtime plugin) and unqualified-access hints, which the
  generated code avoids by qualifying delegate ids.

Not claimed: live rendering in a session, launcher keyboard
focus, notification bus ownership against another daemon, any
upstream Quickshell version (the lint target is the installed
fork), desktop/lock widgets, IPC actions. The generated shell is
run manually by the owner (`qs -p …/quickshell/scarlix` or copy
to `~/.config/quickshell/scarlix` + `qs -c scarlix`); Studio does
not start it outside the guarded shell-switching flow.

## GPUI as a future native runtime candidate (no implementation)

Per the 2026-12-25 kpui/GPUI assessment: GPUI (Zed's native Rust
GPU UI framework, Apache-2.0, own Wayland backend) is recorded as
a candidate for a future standalone native shell/widget runtime
prototype beside Studio — not a migration of Studio's GUI
(Tauri 2 + Svelte 5 stays; GPUI is pre-1.0, its API moves with
Zed's needs, and migrating would mean rewriting the UI and losing
Monaco). kpui (Kotlin Multiplatform reimplementation, 0.1.0,
XWayland on desktop) is inspiration only (three-layer theming,
headless screenshot tests). Nothing GPUI/kpui is implemented in
Milestone R.
