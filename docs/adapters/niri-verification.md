# Niri verification (Milestone M1/M5)

Verified 2026-12-23 against the installed niri 26.04
(`niri 26.04 (v26.04-modified)`) on the target machine and the
official wiki. No live session was touched; experiments used a
probe config in `/tmp` with `niri validate -c`.

## Overlay-config technique (M1)

- `include "file.kdl"` at the top level of the config, since 25.11;
  `include optional=true "file.kdl"` since 26.04 (missing file is a
  warning, not an error). Includes are positional (they override
  options set before them), merged per section, and **live-reloaded**
  when any included file changes.
  Source: https://niri-wm.github.io/niri/Configuration:-Include.html
- Experiment on the installed binary: a probe `config.kdl` with
  `include optional=true "overlay.kdl"` plus an overlay containing
  `animations { off }`, `layout { gaps 0 }` and an `output` block
  validated with exit 0; empty overlay validated; missing overlay
  (optional) validated with a warning. This is the mechanism Studio
  uses: it writes only its own `scarlix-overlay.kdl`
  (transactionally, with backup/undo), the user adds the one include
  line manually, and leaving a mode empties the overlay.
- Multipart sections (`output`, `window-rule`, `workspace`) are
  inserted as-is, not merged — relevant for display blocks in an
  overlay: they add to, not replace, same-name output blocks in the
  main config. The persistent display export therefore documents
  pasting blocks into the main config as the primary route.

## Display output config (M5)

From `/usr/share/doc/niri/default-config.kdl` (installed package)
and the official Outputs wiki page
(https://niri-wm.github.io/niri/Configuration:-Outputs.html):

```kdl
output "DP-1" {
    // off
    mode "2560x1600@119.963"
    scale 1.25
    transform "90"
    position x=0 y=0
    variable-refresh-rate on-demand=true
}
```

- `mode "<w>x<h>[@<refresh>]"`, fractional `scale`, `transform`
  (`normal`, `90`, `180`, `270`, `flipped`, `flipped-90`,
  `flipped-180`, `flipped-270`, counter-clockwise), `position x= y=`
  in logical (scaled, rotated) pixels, `off` flag.
- `variable-refresh-rate` flag since 0.1.5; `on-demand=true`
  property since 0.1.9 (VRR only for windows matching the
  `variable-refresh-rate` window rule).
- The exact block above (with `variable-refresh-rate
  on-demand=true`) passed `niri validate` in the probe experiment.

## Temporary apply CLI (M5)

From `niri msg output --help` on the installed binary:
`niri msg output <OUTPUT> <off|on|mode|custom-mode|modeline|scale|transform|position|vrr>`,
with `mode <MODE|auto>`, `scale <SCALE|auto>`,
`transform <normal|90|180|270|flipped|...>`,
`position set <X> <Y>` / `position auto`,
`vrr [--on-demand] <on|off>`. Changes are temporary: "not saved
into the config file; if the output configuration subsequently
changes in the config file, these temporary changes will be
forgotten." Studio therefore pairs any real temporary apply with
the auto-revert guard and offers the persistent KDL export.

## Not verified (stays `unknown`)

- `niri msg outputs` JSON shape: no live niri instance was
  available to the no-sudo development account, so Studio does not
  parse it. Live output discovery is `unknown`; Display Deck edits
  sample/manual profiles.
- Identify overlay on real outputs: no verified niri/Noctalia
  interface found; Identify flashes numbers on the Studio canvas.
- Noctalia notification suppression / shell visibility IPC: not
  verified from official sources; mode intent only, never executed.

## Compositor layer: keybinds, window rules, layout (Milestone P)

Verified 2026-12-25 against the installed niri 26.04
(`niri 26.04 (v26.04-modified)`), the shipped
`/usr/share/doc/niri/default-config.kdl`, `niri msg action --help`
on the installed binary, the official wiki (Configuration:
Window Rules / Layout / Include), and offline `niri validate -c`
experiments with a probe config in `/tmp` that includes the
generated file. No live session was touched and no `niri msg`
command was sent to a running compositor (`--help` only).

- **Actions**: `niri msg action --help` lists every action the
  editor offers (close/focus/move/consume/expel/swap/center/
  preset/floating/overview/screenshot/hotkey-overlay/power/quit,
  workspace/monitor variants, `set-column-width`,
  `set-window-height`, `switch-layout`, `spawn`). The universal
  rice action ids map 1:1 to these names; `launch-app` renders as
  `spawn "<declared app name>";` with exactly one argument.
  `spawn-sh` exists upstream but is deliberately not
  representable in a rice (settings only, no shell commands).
- **Binds syntax** from the default config: `Mod+Q { close-window; }`,
  modifiers `Mod`/`Super`/`Ctrl`/`Alt`/`Shift` plus an XKB key
  name, `focus-workspace 1` (index) and `focus-workspace "chat"`
  (name) both validated, `set-column-width "-10%"`,
  `switch-layout "next"`.
- **Window rules** from the default config + wiki:
  `match app-id="..." title="..."` (regular expressions),
  `open-floating`, `open-maximized`, `open-fullscreen`,
  `open-on-workspace "chat"`, `opacity 0.9`,
  `geometry-corner-radius 12`, `clip-to-geometry true` — all in
  the validate probe. Regex backslashes are escaped in the KDL
  string (`"^org\\.telegram\\.desktop$"` in the file).
- **Layout** from the default config: `gaps`, `center-focused-column
  "never"|"always"|"on-overflow"`, `default-column-width
  { proportion 0.5; }`, `focus-ring { width, active-color,
  inactive-color }`, `border { ... }`, and `off` variants of
  focus-ring/border — all validated. Gaps/border/focus-ring/corner
  radius are logical pixels; the adapter rounds to integers.
- **Include**: the generated file is installed as
  `~/.config/niri/scarlix-rice.kdl` and pulled in by one manual
  line at the end of the user's config,
  `include optional=true "scarlix-rice.kdl"` (positional,
  live-reloaded, missing file is a warning — re-verified: probe
  with the include target removed still validated with a warning).
  Studio never edits the user's config.
- **Experiments** (2026-12-25, probe in `/tmp`): full generated-
  shape file (layout + global corner-radius rule + floating/
  workspace/opacity/maximized rules + 18 binds incl. spawn,
  workspace index+name, percent and switch-layout arguments)
  validated exit 0 ("config is valid"); off-variants validated
  exit 0; the adapter's golden-test file validated exit 0; a bogus
  action (`teleport-window`) failed validation exit 1, so the
  check is meaningful.

## Hyprland: not generated (unknown)

Hyprland is not installed on the target machine, and its config
format is mid-transition: legacy hyprlang `hyprland.conf` vs Lua
`hyprland.lua` since 0.55, with conflicting reports on which file
wins when both exist. Without an installed binary to validate
against, Studio claims nothing: every Hyprland cell in the
capability matrix is `unknown` and no Hyprland file is generated.
The same applies to other compositors and to niri blur intent
(carried in the rice model only).

## Minimize-to-toast (Milestone X, read 2026-12-28)

niri has no native minimize: the official IPC Action list
contains no minimize action and window rules have no
minimize property; Noctalia documents minimise only for
Umbriel/KDE/labwc, not niri. The toast is therefore an
emulation, mechanism inspired by Rustnot/Noctaliafloating
(MIT, config repo): the real window shrinks to a small
floating card (360x120) stacked at the screen edge via
`niri msg` IPC (`focus-window --id`,
`move-window-to-floating`, `set-window-width/height`,
`move-floating-window`) and restores on the next toggle.

Studio generates its own per-window implementation (python3
stdlib helper + KDL bind fragment with an absolute spawn
path placeholder), opt-in via a separate include line.
Verified KDL/IPC shapes come from the official window-rule
and include docs (`include` since 25.11, `optional=true`
since 26.04) and the reference scripts. Unknown until live
verification: exact `set-window-width --id` support (the
helper focuses first instead), minimum window sizes of real
apps at toast size, tiled column position after
`move-window-to-tiling`, Mod+M conflicts with user binds.
