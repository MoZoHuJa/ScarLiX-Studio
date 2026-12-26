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

## Live bar data (2026-12-26, point 12)

Verified the same way, from the installed QML type info
(`*.qmltypes` under `/usr/lib/qt6/qml/Quickshell/`) on hugox:

- `Quickshell.Services.UPower`: singleton `UPower`
  (`displayDevice`, `devices`, `onBattery`); `UPowerDevice`
  properties `ready`, `isPresent`, `isLaptopBattery`,
  `percentage` (0..1 fraction), `state`, `timeToEmpty`,
  `timeToFull`; `UPowerDeviceState` values `Unknown`, `Charging`,
  `Discharging`, `Empty`, `FullyCharged`, `PendingCharge`,
  `PendingDischarge`.
- `Quickshell.Networking`: singleton `Networking` (`devices`,
  `backend`, `wifiEnabled`, `connectivity`); `NetworkDevice`
  (`name`, `connected`, `state`, `type`); `WifiDevice`
  (`networks`, `scannerEnabled`); `WifiNetwork` (`name`,
  `connected`, `signalStrength` — the generated shell shows the
  SSID only, not a guessed signal scale).
- `Quickshell.Services.Pipewire`: singleton `Pipewire`
  (`defaultAudioSink`, `ready`); `PwNode.audio` with
  `PwNodeAudio.volume`/`muted`; `PwObjectTracker` is required
  for live audio properties (Quickshell documentation/examples).
- `Quickshell.Io.FileView`: `path`, `text()`, `reload()`,
  `watchChanges`, `printErrors`, `onLoaded`/`onLoadFailed`
  signals (documentation/examples; the type info exposes the
  internal `__path`/`__text` backing properties). The generated
  CPU/RAM readers poll `/proc/stat` and `/proc/meminfo` with a
  2 s Timer + `reload()` instead of `watchChanges`, because
  procfs does not deliver reliable change notifications.

Weather has no Quickshell service. It is generated only from an
explicit opt-in rice configuration (latitude/longitude +
`open-meteo` source) as a visible `XMLHttpRequest` to
`api.open-meteo.com` every 30 minutes; without the configuration
the generated file contains no network code. Details:
`docs/rice/live-widgets.md`.

Still not claimed: live rendering of any of these bindings in a
session (battery/network/volume values on real hardware are
owner-verified), brightness/temperature/bluetooth live data
(no verified source wired yet — those pills stay labels).
