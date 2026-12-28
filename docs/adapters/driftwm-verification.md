# driftwm adapter verification (Milestone X)

Read 2026-12-28 from the official repo
(github.com/malbiruk/driftwm), `config.reference.toml` and
`docs/` on main (version 0.24.0, commit b5f941a). driftwm is
GPL-3.0-or-later: Studio uses the documented config format
only, never upstream code or assets.

## Verified

- Config: `~/.config/driftwm/config.toml`, TOML, one file, no
  include key, no schema-version key. A typo'd key name
  rejects the whole file; missing fields fall back to
  built-in defaults. Validate with `driftwm --check-config`;
  reload is automatic on save. Top-level keys (`mod_key`,
  `autostart`, …) must precede the first `[section]`.
- `[canvas] size = "infinite" | [w, h] | "windows"`,
  `[zoom] min/max/step`, `[snap] gap/outer_gap` (gaps live
  in snap), `[decorations]` (bg/fg_color, corner_radius,
  border_width, border_color(_focused), font, opacity,
  blur), `[effects] blur_radius`, `[background] type`.
- `[keybindings] "mod+key" = "action"` with a documented
  action vocabulary (close-window, toggle-fullscreen,
  maximize-window, center-window, focus-nearest <dir>,
  zoom-to-fit, spawn <cmd>, quit, …). Binds add to defaults.
- `[[window_rules]]` with `app_id`/`title` matchers (exact,
  `*` wildcard, `/regex/`), fields incl. fullscreen,
  opacity, corner_radius, blur, pinned_to_screen, widget.
- Layer-shell shells work above driftwm (docs name Noctalia,
  DankMaterialShell, Wayle); the shell starts from
  `autostart` (entries run via `sh -c`). Layer surfaces match
  window rules by namespace as `app_id`; global decoration
  blur/opacity do not apply to them.
- IPC exists (`driftwm msg`, JSON subscribe) — Studio does
  not drive a live session.

## Generated (partial)

Canvas/zoom/snap, decorations from theme tokens + glass
material, keybinds with verified action mappings only,
window rules with exact matchers only, autostart with plain
declared application names only (shell syntax refused).

## Unknown / not generated

- Exact Noctalia autostart command and layer namespace
  (undocumented upstream) — never guessed.
- `ext-background-effect-v1` support.
- Latest release tag (only main 0.24.0 verified); the format
  may change between releases.
- No driftwm version is tested by Studio. Live test belongs
  in a separate session, never the owner's main one.
