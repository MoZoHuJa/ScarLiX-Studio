# COSMIC adapter — verification evidence

Date: 2026-12-25 (feature point 7). Sources: official
`pop-os/libcosmic` (master `ea55b48`, MPL-2.0),
`pop-os/cosmic-settings` 1.12.0 (GPL-3.0, format studied, no
code copied), shipped defaults under `/usr/share/cosmic/` on
hugox (COSMIC 1.12.0). Support is claimed for COSMIC 1.12.0.

## Verified format

- cosmic-config: one RON file per key under
  `~/.config/cosmic/<CONFIG_ID>/v<VERSION>/<key>`; Theme and
  ThemeBuilder are **v2** in 1.12 (`CosmicTheme.Dark/Light`,
  `.Dark.Builder/.Light.Builder`), Mode is v1. v2 colors are
  hex strings `"#RRGGBBAA"`.
- ThemeBuilder has 26 fields; required in a `.ron` import file:
  `palette` (enum `Dark(…)`/`Light(…)` with 34 color fields),
  `spacing`, `corner_radii`, `neutral_tint`, `bg_color`,
  `primary_container_bg`, `secondary_container_bg`,
  `text_tint`, `accent`, `success`, `warning`, `destructive`,
  `gaps`, `active_hint`, `window_hint`. The rest have defaults.
- GUI import (Settings → Desktop → Appearance → Import)
  accepts `*.ron`/`*.zip`, creates a bundle, does **not**
  activate it, and preserves the current appearance first.
  Interface keys (`spacing`, `gaps`, `frosted*`, `alpha_map`,
  `active_hint`) are preserved from the live theme on import.
- Writing live Builder/Theme key files directly is unsafe:
  partial writes, stale Builder, and a broken RON key breaks
  loading instead of falling back. Studio never does it.
- `cosmic-settings appearance import <file.ron>` applies live
  immediately; it is not a validator. Bundle ZIPs can be
  validated offline with `cosmic-bundle-validator` (GPL-3.0,
  external tool only).

## What Studio generates (partial)

One importable `cosmic/scarlix-theme.ron` ThemeBuilder file:
palette (neutrals interpolated background → text, accents from
tokens), spacing defaults, corner radii from shape tokens,
tints/accent/success/warning/destructive, gaps, frosted.
Export goes to a chosen directory; import and activation are
the user's clicks in COSMIC Settings.

## Not generated / unverified

- Bundle ZIP, wallpaper/icon/cursor/font assets, panel/dock
  layout, shortcuts, window rules.
- Live import/activation on hardware: owner-verified only; no
  COSMIC session was launched for this work.
- Format stability after 1.12 (bundle format v1, Theme v2).
