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
