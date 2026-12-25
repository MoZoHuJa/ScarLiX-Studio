# COSMIC adapter — verification evidence

Date: 2026-12-25 (feature point 7). Installed on hugox:
COSMIC 1.12.0 (cosmic-settings 1.12.0-2.1, cosmic-comp
1.12.0-2.1). Support is claimed for COSMIC 1.12.0 / config v1
only.

## Verified from the installed package

Shipped defaults under `/usr/share/cosmic/` (cosmic-settings):

- Theme config is cosmic-config: one RON file per key under
  `com.system76.CosmicTheme.Dark.Builder/v1/` and
  `com.system76.CosmicTheme.Light.Builder/v1/` (ThemeBuilder),
  plus the built `CosmicTheme.Dark/Light` key sets and
  `CosmicTheme.Mode/v1/{auto_switch,is_dark}`.
- Builder keys: `accent`, `active_hint`, `bg_color`,
  `corner_radii`, `destructive`, `gaps`, `is_frosted`,
  `neutral_tint`, `palette`, `primary_container_bg`,
  `secondary_container_bg`, `spacing`, `success`, `text_tint`,
  `warning`, `window_hint`.
- Shapes read verbatim from the shipped files: `accent` is
  `Some((red: f, green: f, blue: f))`, `bg_color` adds
  `alpha: 1.0`, `corner_radii` is a struct of
  `radius_0/xs/s/m/l/xl` 4-tuples, `gaps` is `(0, 8)`,
  `is_frosted` is a bool, unset optional colors are `None`.
- Theme bundles ship as
  `com.system76.CosmicThemeBundle.<name>.{Builder,Theme,Background,Package}`.

## What Studio generates (partial)

ThemeBuilder key files for the Dark or Light builder (chosen
from the token variant): `accent`, `bg_color`, `neutral_tint`,
`text_tint`, `success`, `warning`, `destructive`,
`corner_radii`, `gaps`, `is_frosted`. Export goes to a chosen
directory; installing is a manual copy into `~/.config/cosmic/`.
Studio never writes live COSMIC config.

## Not generated / unverified

- `palette`, `spacing`, container backgrounds, `window_hint`,
  `active_hint`: shapes are complex or semantics unverified, so
  they are left at the user's existing values.
- Panel/dock layout, shortcuts, window rules: not generated.
- Live rendering in a COSMIC session: owner-verified only; no
  session was launched for this work.
- Newer COSMIC releases use `v2` key directories upstream; the
  v1 shapes here are pinned to 1.12.0 and must be re-verified
  before claiming newer versions.
