# Shell/Rice Studio (Milestones N/O/P/Q/R)

A rice is a whole desktop composition stored as data in an SUDP
project: `rice/rice.json` (schema `schemas/rice/rice-1.0.0.json`)
with shell, compositor, theme and applications layers. The model
is target-independent (ADR-003): it names a shell/compositor and
describes layout intent; adapters render verified target formats.

## Draft discipline

The editor edits a draft. Nothing on the live desktop changes
until the user plans an export, reviews files/warnings/diff and
applies it transactionally (backup, rollback, undo, doctor —
Milestone G) into a user-chosen directory. Installing into the
live shell configuration stays a manual step.

## Editor

- Live plate preview (bar, desktop widgets, lock widgets) themed
  from the rice tokens; hovering a chapter or widget highlights
  the matching plate element.
- Bar chapter: position (top/bottom/left/right), form
  (strip/floating/pills/framed), thickness, margins, padding,
  widget spacing, radius, opacity, capsules, and drag-and-drop
  start/center/end lanes with add/remove/enable.
- Desktop/Lock chapters: drag widgets on the plate, anchor them
  on a 3×3 grid, or set X/Y/rotation precisely.
- Theme chapter: variant and palette name; tokens sync from the
  current project theme (one source of truth).
- Compositor chapter (Milestone P): layout sliders (gaps, border,
  focus ring, corner radius, center-focused-column, default column
  width), a keybind table with duplicate-chord conflict detection
  (actions only from the verified niri 26.04 list; launch binds
  carry a declared application name only — shell commands are not
  representable), a window-rule form (match app-id/title,
  floating/maximized/fullscreen, workspace, opacity, clip), and
  the compositor capability matrix. User keybinds survive theme
  and shell changes (L3 rule); editing a bind marks it `user`.
- System chapter: application names (terminal/launcher/font).
- Preset & Gallery chapter (Milestone Q): preset export, local
  gallery with color/darkness filters and wallpaper preview,
  Try-as-draft vs validated Install, and dotfiles export.

## Noctalia rendering (verified 5.8.0)

The adapter renders one declarative file
`noctalia/scarlix-rice.toml` plus `palettes/<Name>.json`, the
universal `rice/rice.json` and the export manifest. Every emitted
key was verified against the installed 5.8.0 binary
(`noctalia config export full`) and the official desktop-widget
docs; see `docs/adapters/noctalia-verification.md`. Unknown bar
widget kinds, desktop widget kinds and settings keys are refused
as unknown, never guessed.

Installation is manual: copy the TOML into `~/.config/noctalia/`
as its own file (every `*.toml` there is loaded, so the user's
own config is never edited) and the palette into
`~/.config/noctalia/palettes/`. GUI/editor overrides in the state
`settings.toml` may win over declarative files (documented
behavior), and live reload/rendering in a running session remains
owner-verified only.

## Niri rendering (verified 26.04, Milestone P)

Export target `niri` renders `niri/scarlix-rice.kdl` plus the
universal rice model and manifest, through the same transactional
plan/apply (diff before Apply, backup/rollback/undo/doctor).
Install is manual and one line: copy the file to
`~/.config/niri/scarlix-rice.kdl` and add
`include optional=true "scarlix-rice.kdl"` at the end of
`~/.config/niri/config.kdl`. Studio never edits the user's config;
removing the line returns to the previous setup. Every emitted
construct was verified against the installed niri 26.04 (default
config, `msg action --help`, official wiki, offline
`niri validate` experiments) — see
`docs/adapters/niri-verification.md`. Support is claimed for
26.04 only. Blur intent stays model-only (`unknown`).

The capability matrix is honest per feature
(supported/partial/unsupported/unknown): niri 26.04 supported for
keybinds/window rules/layout and stays the primary compositor.
Hyprland 0.57.2 is the second session / gaming target (point 6):
the adapter generates one Lua module
(`hyprland/scarlix-studio.lua`, decoration/blur/animations,
keybinds, window/workspace rules, dwindle/master/scrolling/
monocle layouts, autostart application names, opt-in gaming
preset) installed with one `pcall(require, "scarlix-studio")`
line; legacy `.conf` is never generated. Verified offline with
`Hyprland --verify-config` on the installed 0.57.2 — see
`docs/adapters/hyprland-verification.md`. Shell-command binds
are unsupported by design on every target; autostart carries
declared application names only. Other compositors stay
`unknown`.

## Safety

A rice is settings only. Validation rejects command/script/exec
keys anywhere, absolute paths, URLs and secrets. Opening,
editing or exporting a rice never executes code.

## Preset packages, gallery and dotfiles (Milestone Q)

A preset shares a rice as data only. The deterministic package
(same `.tar.gz` format as Milestone F/K, sanitization from I2,
optional HMAC signature from K3) carries exactly five payload
files: `project.sudp.json`, `preset/preset.json` (schema
`schemas/preset/preset-1.0.0.json`: author, version, license,
dependencies, computed isDark/dominant color), `rice/rice.json`,
`theme/tokens.json` and a generated `README.md`.

The allowlist validator is the security core and runs on export,
import, gallery scan and install: only allowlisted paths and
metadata keys, no command/script/exec keys anywhere, no secrets,
no URLs, no absolute/personal paths, no declared permissions,
manifest/metadata agreement, and a license audit (permissive and
copyleft SPDX identifiers named, unknown licenses warned, missing
license refused). Trust levels never overclaim: a local package
stays `local-unverified` even with a valid HMAC signature.

The gallery scans strictly local sources (preset package files or
a folder containing them); nothing is downloaded and no external
assets are bundled. Cards preview on the user's own wallpaper
(read locally in the UI, never uploaded), filter by query, hue
family and dark/light, and show validation findings. Try imports
the preset as an editor draft (desktop unchanged, revertable);
Install validates first, then uses the package plan/apply into a
library folder.

Dotfiles export renders a local folder — rice model, tokens,
preset metadata, generated Noctalia TOML and niri KDL, and a
README with install instructions and include lines — with a
per-file diff before Apply. Differing files are written as
`<path>.new` unless overwrite is approved; apply is
transactional (backup/rollback/undo/doctor). `git init` runs only
on explicit request and never commits or pushes. Personal paths
and secrets are redacted before export and reported.

## More targets and own shell (Milestone R)

Export targets now cover the whole shell landscape, each with an
honest status in the Targets & Import chapter and the capability
matrix (diff before Apply and transactional apply for all):

- **Caelestia (partial)** — sparse `caelestia/shell.json` with
  `bar.entries` (lanes joined by spacers), `bar.statusIcons`,
  persistence and appearance scales, from verified example-config
  ids. Colors stay dynamic upstream; position/form/thickness have
  no verified keys; no version is claimed as tested (installed
  2.6.0 was not run in a session). Install is a manual merge.
- **Waybar 0.16.0 (partial)** — `waybar/config.jsonc` +
  `waybar/style.css` (GTK CSS from tokens) with verified module
  names only. Kinds without a module are omitted with a warning,
  never rendered as `custom/*` (commands). Bar only: no desktop
  widgets, launcher or notifications.
- **ScarLiX Shell / own Quickshell (partial)** — Studio-generated
  `quickshell/scarlix/shell.qml` (bar pills, launcher over desktop
  entries, notification popups) plus a README. Own templates only;
  Quickshell (LGPL-3.0) is an external runtime. Lint-verified
  offline against the installed noctalia-qs 0.0.12; live rendering
  is owner-verified only. Non-clock/launcher pills are labels —
  no system data is faked.
- **DMS (unknown)** — settings schema unverified and not installed
  on the development machine; export is refused with the limit
  named instead of guessing a settings file.

Evidence: `docs/adapters/caelestia-verification.md`,
`docs/adapters/waybar-verification.md`,
`docs/adapters/quickshell-verification.md`,
`docs/adapters/dms-verification.md`.

## Import / rebuild an existing rice (Milestone R)

The Targets & Import chapter rebuilds a draft from a dotfiles
directory, read-only: Studio's own `rice/rice.json`, Waybar
`config.jsonc`/`config` + `@define-color` tokens from `style.css`,
Caelestia `shell.json` entries/status icons/scales/font, and
simple niri KDL layout values. Programmable parts (Quickshell
QML, custom modules with commands) and unverified schemas (DMS
settings) are reported as `unknown` findings — never executed,
never guessed into the model. Symlinked/oversized files are
skipped. The source dotfiles and the live desktop are unchanged;
the result is an editor draft.

## GPUI candidate (recorded, not implemented)

GPUI (Zed's native Rust GPU UI, Apache-2.0) is recorded as a
candidate for a future standalone native shell/widget runtime
prototype beside Studio. Studio's GUI stays Tauri 2 + Svelte 5:
GPUI is pre-1.0 with an API that moves with Zed's needs, and
migrating would mean rewriting the UI and losing Monaco. kpui is
inspiration only. See `docs/adapters/quickshell-verification.md`.
