# Ready-made ScarLiX templates

ScarLiX Studio ships three complete, ready-made environments designed
for Morena's work. They appear first when creating a Shell / Rice
draft, each with a plate preview (bar position, shell/compositor,
palette swatches and highlights), and as the first built-in presets
for one-click/one-command use:

```bash
scarlix-studio preset --list
scarlix-studio preset scarlix-dev -o ~/scarlix-presets/dev
scarlix-studio preset scarlix-gaming -o ~/scarlix-presets/gaming
scarlix-studio preset scarlix-family-focus -o ~/scarlix-presets/family
```

Creating a draft or applying a preset writes data only. The live
desktop changes only after the reviewed transactional export apply;
preset writes refuse overwrite without explicit approval and can be
undone.

## ScarLiX Dev

- niri + Noctalia, Violet Night dark palette, floating top bar.
- Launcher, workspaces, active window, clock, live CPU/RAM chips,
  network, volume, notifications, control center and session.
- System-monitor and clock desktop widgets.
- Scrolling layout, 10 px gaps, centered column on overflow.
- `Mod+E` editor (`code`), `Mod+B` browser (`firefox`), editor and
  browser workspace rules, JetBrains Mono intent.

## ScarLiX Gaming

- Hyprland + Noctalia, Ember Dusk dark palette, minimal bottom pill
  bar with workspaces, volume, network, clock and session.
- No desktop widgets, no blur, no animations, 6 px gaps, dwindle
  layout and the experimental gaming/tearing intent enabled.
- Steam autostart intent, `Mod+G` Steam launch bind and a dedicated
  game workspace rule. Autostart is an application name only; the
  adapter renders it only where the mechanism is verified.

## ScarLiX Family / Focus

- niri + Noctalia, Forest Mist dark palette, large framed top bar
  for readability.
- Launcher, workspaces, clock, weather label (opt-in only; no
  coordinates and no network code until configured), volume,
  network, battery, control center and session.
- Welcome, calendar and clock desktop widgets.
- Scrolling layout, 16 px gaps, always-centered focused column,
  `Mod+B` browser and a maximized family browser rule, Inter intent.

The older Cozy Top, Minimal Strip and Bottom Dock layout templates
remain available after the three ready-made environments.
