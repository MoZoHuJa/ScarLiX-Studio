# Mandara adapter verification (Milestone X)

Read 2026-12-28 from the official docs (mandara.sh) and repo
(github.com/theHamdiz/mandara). Mandara is GPL-3.0-or-later:
Studio uses the documented config format only, never
upstream code or assets. The web docs reported v0.68.0; no
version is claimed tested.

## Verified

- Main config `~/.config/mandara/config.toml`, watched live;
  Mandara rewrites it on save (comments are not preserved),
  unknown keys from newer versions carry over. Studio
  therefore exports a **merge fragment**, never a whole
  config replacement.
- Bars: `[bars]` with `order`, `[bars.<id>]` with `name`,
  `position` (top|bottom|left|right), `layout`, `height`
  (up to 60), `left`/`center`/`right` plugin-id lists,
  `opacity`, `blur`, `tint`, `panel_radius`, `item_capsules`
  and item-shape keys. The legacy `[bar]` table is migrated
  upstream and never written.
- `[style]` component designs with documented value sets
  (incl. `button_design = "glass"`), `surface_corners`,
  `radius_scale`; `[style.ink]`; `typography.ui_font` /
  `display_font` / `widgets_font`.
- Desktop widgets: `[[desktop.widgets.items]]` with `id`,
  `kind` (clock, weather, media, monitor, todo, note,
  visualizer, date, …) and `[desktop.widgets.items.place]`
  (`anchor`, `x`/`y` as -1..1 display fractions, `scale`,
  `opacity`, `rotation`, …).
- Looks: `[looks] active`, built-in look ids, child look
  files `~/.config/mandara/looks/<id>.toml` with `format = 1`
  and a `parent`; import validation is strict (unknown key
  = rejection).

## Generated (partial)

Merge fragment: `[bars]` + `[bars.main]` (position, height,
opacity, panel radius, capsules, verified plugin ids only —
clock, resources, net-speed, taskbar), `[style]` glass
button design when the rice has a material, `[typography]
ui_font`, desktop widgets with verified kinds (id/kind/place
only). Unmapped kinds are omitted with a warning.

## Unknown / not generated

- `theme.source` / `theme.mode` serialization: the palette
  is seed-generated upstream (Material You HCT), not a hex
  list, and the exact stored form is undocumented. Theme
  colours therefore do not export; pick a built-in Look or
  wallpaper colours in Mandara.
- `bar.style` stored string, full bar plugin-id catalogue,
  per-kind widget schemas, look `[[widgets]]` schema,
  profiles format.
- No Mandara version is tested by Studio; live rendering is
  owner-verified only.
