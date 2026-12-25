# Theme Engine runtime and export formats (Milestone J)

Implementation: `crates/scarlix-core/src/palette.rs` (generation,
image sampling, dark/light specialisation),
`crates/scarlix-core/src/export_formats.rs` (colors.json, base16/
Stylix, presets.json import), Tauri commands `theme_palette_catalog`,
`theme_generate_from_image`, `theme_generate_from_seeds`,
`theme_generate_offline`, `theme_specialize_variant`,
`theme_variant_pair`, `theme_export_formats`,
`theme_plan_format_export`, `theme_apply_format_export`,
`theme_import_colors`, `theme_import_presets`, `theme_import_base16`;
UI in `src/lib/PaletteStudio.svelte` (Palette & Variants section,
dark/light quick switch in the topbar).

Everything is Studio's own implementation. No code, palette or
asset was taken from another project (Studio is MIT-licensed);
the offline palettes are seed colors invented here,
and no wallpaper is bundled or downloaded.

## J1 Runtime theming: wallpaper → palette → restyle

Dominant colors are extracted with a 4-bit-per-channel histogram
over a strided sample (about 65k pixels), then a full 12-color
token set is derived in HSL space: the strongest saturated seed
sets the primary hue, distinct seed hues become secondary/accent
(derived by rotation, and reported, when the image does not offer
them), surfaces are tinted neutrals, and text/muted/accent roles
are contrast-adjusted against the background (text ≥ 7:1,
muted ≥ 4.5:1; the UI lists every checked pair). Typography,
shape, spacing and effects are preserved from the current draft,
so generation restyles colors atomically and nothing else.

Named generation modes (Studio's own names):

| Mode | Variant | Character |
|---|---|---|
| Midnight | dark | calm dark theme from the seed hues |
| Daylight | light | bright light theme from the seed hues |
| Vivid | dark | saturated; accents carry the wallpaper energy |
| Velvet | dark | muted dark for a quiet desktop |
| Porcelain | light | muted light, paper-like surfaces |

Sources, all offline:

- **Wallpaper file** the user names. It is read-only, never
  copied into the project, and only sampled.
- **Offline palettes** — six built-in seed sets (Violet Night,
  Forest Mist, Ember Dusk, Ocean Glass, Rose Porcelain,
  Sandstone).
- **Dominant colors** entered by hand — the path for image
  formats Studio does not decode.

The generated palette is previewed as a split before/after
comparison with its seeds, shares, notes and contrast checks.
"Use this palette" replaces the draft tokens only: Studio
restyles itself immediately, and writing still goes through
project save or an adapter/format export plan with diff,
overwrite approval, transaction backup, undo and doctor
(ADR-004/006). There is no direct write into any live shell,
terminal, GTK/Qt or editor configuration; those targets receive
the theme through their adapters/formats, installed manually.

### Image decoding limits (honest)

`palette.rs` contains own minimal decoders using the existing
`flate2` zlib support, plus two pure-Rust permissive decoder
crates for JPEG and WebP:

- **PNG**: non-interlaced; gray, RGB, palette, gray+alpha and
  RGBA at 1/2/4/8/16-bit. Interlaced (Adam7) PNGs are refused
  with `PALETTE_IMAGE_UNSUPPORTED`. Chunk CRCs are not verified;
  the zlib stream checksum covers the pixel data.
- **PPM**: `P6` binary and `P3` ASCII, maxval up to 65535.
- **BMP**: uncompressed 24/32-bit.
- **JPEG**: decoded via `zune-jpeg` 0.5 (MIT OR Apache-2.0 OR
  Zlib), output forced to RGB, dimensions checked from the
  headers before the full decode allocation.
- **WebP**: decoded via `image-webp` 0.2 (MIT OR Apache-2.0);
  lossy, lossless and the first frame of animated files, with a
  decoder memory limit derived from the frame size.

Caps: 64 MiB file, 100M pixels; oversized or truncated images
are refused, never partially sampled.

## J2 Export formats

All formats render deterministically from the 29 tokens (no
paths, no timestamps) and are planned/applied through the same
transactional pipeline as adapter exports, with a
`scarlix-export.json` manifest recording format, variant and
content hash.

### colors.json (supported, read + write)

Studio's documented JSON interchange:

```json
{
  "format": "scarlix.colors",
  "formatVersion": "1.0.0",
  "name": "Midnight",
  "variant": "dark",
  "tokenSchemaVersion": "1.0.0",
  "colors": { "background": "#10131C", "…": "…" },
  "typography": { "…": "…" },
  "shape": { "…": "…" },
  "spacing": { "…": "…" },
  "effects": { "…": "…" }
}
```

Reading also accepts `{ "colors": { … } }` and flat color maps,
plus common key aliases (`bg`, `fg`, `foreground`, `error`, …).
Missing tokens are filled from the current draft and reported;
unknown keys and non-hex values are reported, never silently
dropped. Round-tripping Studio's own file reproduces all 29
tokens exactly (tested).

### base16 / Stylix scheme (supported, read + write)

The modern tinted-theming scheme shape — `system: "base16"`,
`name`, `slug`, `author`, `variant`, `palette: base00..base0F` —
which Stylix accepts as a `stylix.base16Scheme` file. SUDP has 12
colors for 16 slots; the mapping is:

| Slot | SUDP color | Slot | SUDP color |
|---|---|---|---|
| base00 | background | base08 | danger |
| base01 | surface | base09 | warning (derived) |
| base02 | surfaceElevated | base0A | warning |
| base03 | border | base0B | success |
| base04 | textMuted | base0C | secondary |
| base05 | text | base0D | primary |
| base06 | text (derived) | base0E | accent |
| base07 | text (derived) | base0F | accent (derived) |

Reading a scheme back (modern or legacy flat form) inverts the
mapping; typography/shape/spacing/effects come from the fallback
draft and that is reported. A non-base16 `system` is refused.

### presets.json (import-only)

Accepted shapes: an array of `{name, colors}` objects, an object
with a `presets` array or map, a name → preset map, or a single
preset object. `variant` or `isDark` is honored when present.
Each preset becomes a complete token set (fallback-filled,
reported) with a split current-vs-preset preview before use.
At most 64 presets per import.

All imports here are **appearance only**: `command`, `exec`,
`script`, `autostart` and friends at any depth refuse the whole
document (`IMPORT_NOT_APPEARANCE_ONLY`), the same gate as capture
import validation. Import documents are capped at 2 MiB.

### COSMIC (partial, rice target)

Verified 2026-12-25 against the installed COSMIC 1.12.0
shipped defaults: cosmic-config ThemeBuilder RON key files
under `com.system76.CosmicTheme.Dark/Light.Builder/v1/`. The
rice export target `cosmic` generates accent, bg_color, tints,
success/warning/destructive, corner_radii, gaps and is_frosted
for manual copy into `~/.config/cosmic/`; panel/shortcuts are
not generated and live rendering is owner-verified only. The
theme-format list still reports COSMIC as `unknown` there
because that pipeline is target-independent interchange, not
the adapter export. Evidence:
`docs/adapters/cosmic-verification.md`.

## J3 Light/dark specialisation

`specialize_tokens` re-derives **every** color atomically from
the current accent hues in the target variant; non-color tokens
are preserved. Specialising to the variant the tokens already
are is a verbatim no-op, so toggling never silently rewrites a
hand-tuned set. The UI offers a large Dark/Light switch in
Palette & Variants, a quick switch in the topbar, and a split
dark/light preview labelling which side is yours and which is
derived. Studio's own chrome (including `color-scheme`) follows
the draft, so the whole app restyles on switch.

The Noctalia adapter exports `dark`, `light` or `both` palette
variants (default `both`): the palette format's optional
dark/light variants are verified evidence, not a guess — see
`docs/adapters/noctalia-verification.md` (official docs: light
omitted = dark serves both; the installed 5.8.0 binary expands a
`--both` token map and accepts a v2 palette file). The source
variant is exported verbatim, the other is the derived
specialisation, and the export plan warning says so. `on_*` text
colors are chosen per accent by contrast (background vs text),
which keeps them readable in both variants. A generated
both-variant palette was also accepted offline by the installed
Noctalia 5.8.0 (`noctalia theme --theme-json … --both`, exact
colors in the expanded token map for both variants; recorded in
`docs/adapters/noctalia-verification.md`). Live behavior in a
running Noctalia session remains unverified, as before.
