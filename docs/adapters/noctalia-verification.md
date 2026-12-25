# Noctalia Upstream Verification (guide §8.4, §26)

Verified 2026-12-22 against two sources. Nothing in the Noctalia
adapter is based on unverified assumptions; claims below name their
evidence. Support is claimed **only for Noctalia 5.8.0**.

## Source 1: installed package on hugox

- `pacman -Qi noctalia`: version **5.8.0-1.1** (CachyOS
  `cachyos-extra-v3`), MIT, upstream URL
  `https://github.com/noctalia-dev/noctalia`, depends on
  `tomlplusplus` (TOML config), no Qt/GTK/Quickshell.
- `pacman -Ql noctalia`: native binary `/usr/bin/noctalia`,
  `/usr/share/noctalia/assets/` (templates for other apps,
  translations, wallpaper), shell completions, README at
  `/usr/share/doc/noctalia/README.md`. No palette schema files ship
  in the package; palettes are compiled in or loaded from the user
  config directory.
- `/usr/share/doc/noctalia/README.md` (shipped with 5.8.0): native
  Wayland shell, "TOML configuration with hot reload, GUI-managed
  overrides, theme/palette support, template application, and IPC";
  config reference at docs.noctalia.dev; compositor integrations
  include Niri.
- `noctalia --version` → `noctalia v5.8.0 (v5.8.0)`.
- `noctalia --help` → commands: `completions`, `config`, `dmenu`,
  `firefox-theme`, `msg`, `plugins`, `theme`.
- `noctalia theme --help` → generates a palette from an image;
  options include `--both`, `--theme-json <file>` ("Load
  precomputed dark/light token maps from JSON"), `-o <file>`,
  template rendering. This is the verified offline validation path
  for palette files.
- `noctalia config --help` → `export`, `replay-report`,
  `settings-count`, `validate [path]`.

### Experiments run against the installed 5.8.0 binary

1. `noctalia theme /usr/share/noctalia/assets/noctalia-wallpaper.png
   --both -o palette.json` produced a **token map** (not a palette
   file): `dark`/`light` objects with the full Material role set
   (`primary`, `on_primary`, `primary_container`, …, `surface`,
   `surface_container`, `outline_variant`, `hover`, `on_hover`,
   `terminal_*`). This confirms role naming in 5.8.0.
2. A hand-written **palette file** in the documented format
   (`{"version": 2, "dark": {15 roles}}`, Midnight colors) was fed
   to `noctalia theme --theme-json file --both`: exit 0, output
   token map contained the exact input colors for `primary`,
   `surface`, `on_surface`, `surface_container`,
   `outline_variant`, `hover`. The installed binary accepts the
   documented palette format and expands it.
3. A config directory with `palettes/Midnight.json` (same file) and
   `config.toml` containing
   `[theme] source = "custom"`, `custom_palette = "Midnight"`,
   `mode = "dark"` passed `noctalia config validate` (both the file
   and the directory form): "✓ Config is valid".

Not tested: loading the palette in a running Noctalia session
(no Noctalia session was running; GUI was not launched), light
variant behavior, template regeneration, plugin API.

## Source 2: official upstream documentation

- Repository `noctalia-dev/noctalia`, release **v5.8.0**
  (2026-12-14, plugin API 63 — plugin API is out of scope here).
- Docs "Theme" (docs.noctalia.dev/noctalia/theming/): `[theme]`
  table in `~/.config/noctalia/*.toml` with `mode`, `shell_mode`,
  `source` (`builtin` | `wallpaper` | `community` | `custom`),
  `builtin`, `community_palette`, `custom_palette` (file name
  without `.json`), `wallpaper_scheme`, `pure_black_dark`,
  `terminal_colors`, `sync_color_scheme`. Custom palettes load
  from the config directory's `palettes/` folder (honoring
  `NOCTALIA_CONFIG_HOME`, then `XDG_CONFIG_HOME`), e.g.
  `~/.config/noctalia/palettes/MyPalette.json`. Missing/invalid
  palette falls back to the built-in `Noctalia` palette.
- Docs "Palette" (docs.noctalia.dev/noctalia/theming/palette/):
  28 user-facing roles; a palette file sets **15 roles** directly
  (`primary`, `on_primary`, `secondary`, `on_secondary`,
  `tertiary`, `on_tertiary`, `error`, `on_error`, `surface`,
  `on_surface`, `surface_container`, `on_surface_variant`,
  `outline_variant`, `hover`, `on_hover`), the rest are derived.
  Palette JSON: optional `dark`/`light` variants (light omitted =
  dark serves both), top-level `version` (current format `2`;
  no version = legacy format 1 with `m`-prefixed keys; newer than
  supported is rejected), optional `base`, optional `terminal`
  object (`background`, `foreground`, `cursor`, `cursor_text`,
  `selection_bg`, `selection_fg`, `normal`/`bright` ANSI sets).
  Full example JSON is in the docs and matches experiment 2 above.
  Former `surface_variant`/`outline` role names are renamed to
  `surface_container`/`outline_variant`.

## Conclusions for the adapter

- Export format: palette JSON, `version: 2`, `dark` variant with
  the 15 roles + derived terminal colors. Golden fixture:
  `crates/scarlix-adapter-noctalia/tests/fixtures/midnight-palette.json`.
- Install location (manual step): `~/.config/noctalia/palettes/`
  plus `[theme] source/custom_palette` in `~/.config/noctalia/*.toml`.
  The adapter never writes there itself.
- Tested version claim: **5.8.0 only**. Other 5.x versions are
  plausible but unverified and are not claimed.
- Rollback: remove the palette file / point `source` back to
  `builtin`; an invalid palette falls back to built-in anyway
  (documented behavior).

## Milestone J3 experiment (2026-12-23)

A both-variant palette generated by the adapter from the Midnight
sample (dark verbatim, light derived atomically;
`cargo run -p scarlix-adapter-noctalia --example dump_palette`)
was fed to the installed 5.8.0 binary:
`noctalia theme --theme-json palette.json --both` exited 0 and
the expanded token map carried the exact input colors for both
variants (dark primary `#9B87FF` / surface `#191E2B`; light
primary `#3318BF` / secondary `#228B87` / tertiary `#B16E16` /
surface `#FBFBFC`). This verifies the `dark`+`light` v2 palette
shape offline. Loading it in a running session (hot reload,
light-mode rendering) remains untested — no GUI was launched.

## Milestone O experiment (2026-12-25): rice layout config

Verified against the installed 5.8.0 binary and official docs
before any layout generation was written:

- `noctalia config export full --credentials omit` on hugox prints
  the full effective config (772 lines), including `[bar] order`,
  `[bar.default]` (`position`, `thickness`, `margin_ends`,
  `margin_edge`, `padding`, `widget_spacing`, `radius`,
  `background_opacity`, `capsule`, `enabled`, and the
  `start`/`center`/`end` lanes with the default widget names),
  `[desktop_widgets]`/`[lockscreen_widgets]` (`enabled`,
  `schema_version = 2`, `[*.grid]`), and `[widget.<name>]`
  definition tables (`active_window`, `cpu`, `date`, `media`,
  `ram`, `spacer`, `temp`, volume/network/keyboard kinds).
- Official docs (docs.noctalia.dev/noctalia/desktop/widgets/):
  layouts are declared in `~/.config/noctalia/*.toml`; instances
  are `[desktop_widgets.widget.<id>]` with `type`, `output`,
  `cx`, `cy`, `box_width`, `box_height`, `rotation` (radians),
  `enabled` and `[*.settings]`; `widget_order` is authoritative;
  the schema mirrors to `[lockscreen_widgets]`; GUI/editor
  overrides live in the state `settings.toml` and win over
  declarative files. Shipped desktop widget types: `button`,
  `calendar`, `clock`, `label`, `welcome`, `audio_visualizer`,
  `fancy_audio_visualizer`, `sticker`, `weather`, `media_player`,
  `volume`, `sysmon`.
- Experiment: the sample rice rendered by
  `cargo run -p scarlix-adapter-noctalia --example dump_rice`
  into a temp config directory with its palette passed
  `noctalia config validate <dir>` ("✓ Config is valid", exit 0)
  on the installed 5.8.0 binary, for bar positions top, bottom,
  left and right.

Not tested: loading the generated file in a running Noctalia
session (hot reload, bar/widget rendering, interaction with
existing `settings.toml` overrides). Studio therefore exports to
a user-chosen directory and documents manual installation; it
never writes into the live config directory.
