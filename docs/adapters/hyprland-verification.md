# Hyprland adapter verification

Date: 2026-12-25 (feature point 6). niri stays the primary
compositor; Hyprland is the second session / gaming target.

## Target

- Hyprland **0.57.2** installed on the development machine
  (hugox, CachyOS): `Hyprland --version` reports 0.57.2,
  commit `11cbc6c577b84ffb1edf4df3fc5b6128c3ae6947`.
- Lua 5.5.1 (`lua -v`, `luac` available).
- Support is claimed for **0.57.2 only**. The `hl.*` API drifts
  between 0.5x releases; the capability matrix pins the version.
- Legacy hyprlang `.conf` was removed upstream in 0.57 and is
  never generated. Releases < 0.55 have no Lua config at all.

## Sources

- Official wiki 0.57: config options, dispatchers, window rules,
  workspace rules, animations, autostart
  (https://wiki.hypr.land/0.57.0/configuring/).
- Shipped example `/usr/share/hypr/hyprland.lua` and type stubs
  `/usr/share/hypr/stubs/hl.meta.lua` from the installed package.
- Analysis: `hyprland-niri-umbriel.md` research note (2026-12-25).

## What is generated

One Studio-owned module `hyprland/scarlix-studio.lua`, installed
by the user to `~/.config/hypr/scarlix-studio.lua` plus one line
at the end of their `hyprland.lua`:
`pcall(require, "scarlix-studio")`. Studio never edits the user's
config. The module contains only declarative `hl.*` calls from
the adapter allowlist:

- `hl.config` general (gaps, border size/colors from theme
  tokens, layout dwindle/master/scrolling/monocle,
  allow_tearing only with the gaming preset), decoration
  (rounding, opacity, shadow, blur), animations switch.
- `hl.curve` + `hl.animation` leaves (example values) when
  animations are enabled.
- Layout parameters per layout (dwindle preserve_split, master
  new_status, scrolling fullscreen_on_one_column).
- `hl.workspace_rule` for workspaces window rules open on.
- `hl.window_rule` float/workspace/maximize/fullscreen/opacity/
  rounding from the rice window rules.
- Gaming preset: `allow_tearing` + game-content rule
  (immediate/no_blur/no_anim). Tearing is experimental upstream,
  so it is opt-in and off by default.
- `hl.bind` for universal actions with a verified dispatcher;
  unsupported actions are omitted with a warning, never guessed.
  Launch binds and autostart carry declared application names
  only — command lines are not representable in a rice.
- Autostart via the fixed `hl.on("hyprland.start", ...)` shape.

Lua is code, so every emitted string is escaped and nothing from
an imported rice/preset is ever emitted as code.

## Offline verification (2026-12-25, hugox)

- `cargo run -p scarlix-adapter-hyprland --example dump_rice`
  renders the Cozy Top template (gaming + autostart on).
- `luac -p` on the generated module: OK.
- `Hyprland --verify-config -c <probe>` where the probe contains
  only `pcall(require, "scarlix-studio")`: **config ok**, exit 0.
- Direct `--verify-config` on the module itself: **config ok**.
- Negative control: a probe with `general.bogus_key` fails with
  `unknown config key 'general.bogus_key'`, exit 1 — validation
  is meaningful, not a rubber stamp.
- No Hyprland session was started; verify-config parses without
  running the compositor. Autostart lives inside the
  `hyprland.start` handler, so verification executes nothing.

## Unverified

- Live behavior in a running Hyprland session (binds, rules,
  blur/animation rendering, tearing on real GPU/driver).
- Other Hyprland versions (API drift), other distributions.
- Conflicts against the user's existing binds (Studio never reads
  the user's config; it reports conflicts inside the rice only).
