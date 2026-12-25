# Waybar adapter — verification evidence

Date: 2026-12-25 (Milestone R). Installed package on the
development machine: `waybar 0.16.0-3.1` (MIT). Support is claimed
for the **0.16.0** config format only; live rendering in a session
is owner-verified only.

Verified from the installed package:

- `waybar --help`: `waybar [-c config] [-s style] [-b bar]`.
- Man `waybar(5)`: config is JSONC named `config` or
  `config.jsonc` in `$XDG_CONFIG_HOME/waybar/`, `~/.config/waybar/`,
  `~/waybar/` or `/etc/xdg/waybar/`; styling is `style.css` in the
  same places. Bar keys: `layer` (top/bottom), `position`
  (top/bottom/left/right), `height`, `width`, `modules-left`,
  `modules-center`, `modules-right`, `margin`,
  `margin-<top|left|bottom|right>`, `spacing`, `name`,
  `reload_style_on_change`.
- Shipped default config `/etc/xdg/waybar/config.jsonc` shows the
  `niri/workspaces` module with `format`/`format-icons`, plus
  `clock`, `tray`, `network`, `pulseaudio`, `battery`, `cpu`,
  `memory`, `temperature`, `backlight`, `keyboard-state`.
- Installed module man pages confirm the module names the adapter
  emits: `waybar-niri-workspaces(5)`, `waybar-niri-window(5)`,
  `waybar-niri-language(5)`, `waybar-clock(5)` (`format` option,
  default `{:%H:%M}`), `waybar-tray(5)`, `waybar-network(5)`,
  `waybar-bluetooth(5)`, `waybar-pulseaudio(5)`,
  `waybar-backlight(5)`, `waybar-battery(5)`, `waybar-mpris(5)`,
  `waybar-cpu(5)`, `waybar-memory(5)`, `waybar-temperature(5)`.
- Shipped `/etc/xdg/waybar/style.css` shows GTK CSS with
  `window#waybar`, `#workspaces button`, module id selectors
  (`#clock`, `#battery`, `#pulseaudio`, …). `@define-color` is
  standard GTK CSS.

Not claimed: any other Waybar version, live rendering, module
options beyond `clock.format`, custom modules (refused by design —
they carry shell commands), desktop/lock widgets, launcher,
notifications (Waybar is a bar only).

Experiment note: no Waybar process was started in any session;
verification is package/docs level plus deterministic generator
tests. Installing the export into `~/.config/waybar/` is a manual
step.
