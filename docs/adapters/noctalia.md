# Noctalia Adapter

Exports SUDP theme colors as a Noctalia **custom palette**
(format version 2). Verified against Noctalia **5.8.0** only — see
[noctalia-verification.md](noctalia-verification.md) for evidence.
Other versions may work but are not claimed as tested.

## What is exported

Into a directory you choose (never into the live configuration):

- `palettes/<ProjectName>.json` — palette with the 15 Noctalia
  color roles plus terminal colors derived from your tokens, in
  the variant you choose: `dark`, `light` or `both` (default;
  Milestone J3).
- `scarlix-export.json` — export manifest (project/adapter
  versions, content hashes).

Mapping honesty: primary/secondary/danger/surface/text/textMuted
map natively; accent becomes `tertiary`, surfaceElevated becomes
`surface_container`, border becomes `outline_variant`; the palette
has no background role, so `on_*` text is whichever of
background/text contrasts better with each accent. Success/warning
reach only terminal colors. Typography, shape, spacing, opacity
and blur have no palette equivalent and are not exported. The
variant your tokens are not is derived atomically from the accent
hues by the Theme Engine (not hand-tuned), and the export plan
warning says which side is derived. The in-app compatibility
report lists every one of these per token.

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
   mode = "dark"   # or "light" to use the light variant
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

- The derived dark/light variant is generated, not hand-tuned;
  check it in the split preview before installing.
- Colors only — no typography/shape/spacing/opacity/blur.
- No live preview and no automatic install. Widget/plugin export is a
  generated scaffold (`plugin.toml` + static Luau entry) for manual
  review/install; see `noctalia-plugin-verification.md`. Data
  providers are declared but not implemented in the scaffold yet.
- Tested against 5.8.0; live-session behavior (hot reload,
  template regeneration) is unverified.

## Milestone H: adapter 2.0

- **Version detection (H1):** the detected `noctalia --version` is
  assessed against the declared support range — exactly the tested
  5.8.0. Other versions report `untested` with a warning; the
  plugin-API range (3..=63) is claimed only for 5.8.0.
- **Schema-driven options (H2):** the adapter declares palette
  name, terminal-colors toggle, variant (dark/light/both since
  Milestone J3) and required plugin API level as an option schema;
  Studio renders the form and the backend validates values.
  Chosen options are recorded in `scarlix-export.json`.
- **Provenance (H3):** the export manifest carries provenance and
  the options record; rendered palette JSON is validated before
  planning and again before applying.
- **Release checklist (H4):** version sync between `plugin.toml`
  and `catalog.toml`, thumbnail/README/translations, declared
  dependencies and review rules, checked from supplied text only.

## Milestone J: dark/light variants

The palette format's optional `dark`/`light` variants are
verified evidence (official docs + installed 5.8.0 binary; see
`noctalia-verification.md`), so the adapter now exports dark,
light or both. Default is `both`: your variant verbatim, the
other derived atomically. See `docs/theme/README.md` for the
specialisation rules. Live light-mode behavior in a running
session is still unverified.
