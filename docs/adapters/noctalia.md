# Noctalia Adapter

Exports SUDP theme colors as a Noctalia **custom palette**
(format version 2). Verified against Noctalia **5.8.0** only — see
[noctalia-verification.md](noctalia-verification.md) for evidence.
Other versions may work but are not claimed as tested.

## What is exported

Into a directory you choose (never into the live configuration):

- `palettes/<ProjectName>.json` — dark-variant palette with the 15
  Noctalia color roles plus terminal colors derived from your
  tokens.
- `scarlix-export.json` — export manifest (project/adapter
  versions, content hashes).

Mapping honesty: primary/secondary/danger/surface/text/textMuted
map natively; accent becomes `tertiary`, surfaceElevated becomes
`surface_container`, border becomes `outline_variant`; background
is reused as the `on_*` text color (the palette has no background
role); success/warning reach only terminal colors. Typography,
shape, spacing, opacity and blur have no palette equivalent and
are not exported. Only a dark variant is generated; Noctalia uses
it for light mode too. The in-app compatibility report lists every
one of these per token.

## Manual installation

1. Export from ScarLiX Studio (Adapter Manager → Noctalia →
   choose destination → review plan/diff → Apply).
2. Copy the palette into your Noctalia config:
   `cp <export>/palettes/<ProjectName>.json ~/.config/noctalia/palettes/`
3. Select it in `~/.config/noctalia/*.toml`:

   ```toml
   [theme]
   source = "custom"
   custom_palette = "<ProjectName>"
   mode = "dark"
   ```

4. Optionally validate offline first:
   `noctalia theme --theme-json ~/.config/noctalia/palettes/<ProjectName>.json --both`
   and `noctalia config validate ~/.config/noctalia/`.

Noctalia hot-reloads TOML configuration (per its README); if the
palette file is missing or invalid, it falls back to the built-in
`Noctalia` palette.

## Rollback

Set `source = "builtin"` (and `builtin = "Noctalia"` if desired)
in the same `[theme]` table, and delete
`~/.config/noctalia/palettes/<ProjectName>.json`. Nothing else was
changed by the export.

## Limitations

- Dark variant only; no light palette generation yet.
- Colors only — no typography/shape/spacing/opacity/blur.
- No live preview and no automatic install. Widget/plugin export is a
  generated scaffold (`plugin.toml` + static Luau entry) for manual
  review/install; see `noctalia-plugin-verification.md`. Data
  providers are declared but not implemented in the scaffold yet.
- Tested against 5.8.0; live-session behavior (hot reload,
  template regeneration) is unverified.
