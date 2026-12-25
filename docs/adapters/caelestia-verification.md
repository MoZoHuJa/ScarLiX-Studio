# Caelestia adapter — verification evidence

Date: 2026-12-23. Source: official `caelestia-dots/shell` README
(github.com/caelestia-dots/shell, main @ 6dfba12 when read).
Upstream license GPL-3.0; Studio's license is undecided, so only the
documented file format is used as a target — no code/assets copied.
Caelestia is **not installed** on the development machine (checked
2026-12-23: no `caelestia`/`qs` binary, no package), so no version is
claimed as tested.

Verified from the README:

- Start: `caelestia shell -d` (preferred) or `qs -c caelestia -n -d`;
  omitting `-d` keeps the shell attached to the terminal.
- IPC: `caelestia shell ...` (example `caelestia shell mpris
  getActive trackTitle`); list commands with `caelestia shell -s`.
  Keybinds via Hyprland global shortcuts. Compositor: Hyprland.
- Config: sparse `~/.config/caelestia/shell.json`, not created by
  default; omitted options use defaults; copying the full example
  config is explicitly discouraged (stale-config risk).
- Per-monitor: `~/.config/caelestia/monitors/<name>/shell.json`
  overrides global; documented example `bar.persistent: false` for
  `DP-1`. Some options ignore per-monitor files (listed upstream;
  notably `appearance.anim.*`, `appearance.transparency.*`).
- Example-config keys used by the adapter: `appearance.rounding.scale`,
  `appearance.spacing.scale`, `appearance.padding.scale`,
  `appearance.font.scale`, `appearance.font.clock`,
  `appearance.font.workspaces`, `bar.persistent`.
- Advanced tokens live in `shell-tokens.json`; upstream warns they
  may change without notice — Studio does not touch that file.
- Colors: the scheme is dynamic from the wallpaper
  (`paths.wallpapersDir` in `~/.config/caelestia/config.json`,
  `scheme.smart.*`); no static palette keys in `shell.json` were
  verified, so theme colors stay `unknown` and are not exported.

Unverified / next step: install Caelestia on a test machine, verify
a version, the sparse export on a live shell, IPC action names via
`caelestia shell -s`, and any static color mechanism.
