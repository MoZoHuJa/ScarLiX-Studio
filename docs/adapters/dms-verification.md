# DankMaterialShell (DMS) adapter — verification evidence

Date: 2026-12-23. Sources: official `AvengeMedia/DankMaterialShell`
core README and `docs/IPC.md` (read via mirrors of the official
repo). DMS is **not installed** on the development machine (checked
2026-12-23: no `dms` binary), so no version is claimed as tested and
the settings schema is unverified.

Verified from official docs:

- `dms run [-d]` starts the shell; `dms restart` / `dms kill` manage
  it; `dms ipc <command>` sends IPC; `dms plugins [...]` manages
  plugins with lockfiles.
- IPC call format: `dms ipc call <target> <function> [args]`;
  documented targets include `audio` (`setvolume`, `increment`,
  `decrement`, `mute`), `brightness` (`set`), `night` (`toggle`),
  `mpris`, `defaultApp`, `powerprofile`. Live listing via
  `dms ipc list` requires DMS running.

Not verified (stays `unknown`, export refused):

- `settings.json` key schema (location `~/.config/DankMaterialShell/`
  is widely documented by third parties, but Studio has not verified
  keys from an official source or a real install).
- Launcher/control-center/notifications/lock/power-menu IPC target
  names (third-party docs only), exact `mpris` function names,
  plugin format, any version.

Next step: install DMS on a test machine, capture `dms ipc list`
and a real `settings.json`, then implement theme export against
that evidence.

## Update 2026-12-25 (Milestone R): still unknown

DMS is still not installed on the development machine and no
official `settings.json` schema was found (only third-party
descriptions). Rice export for DMS therefore stays refused with
`ADAPTER_FORMAT_UNKNOWN`, the capability matrix labels it
`unknown`, and the dotfiles importer reports a DMS settings file
without interpreting it.

## Update 2026-12-25 (point 7): documented surface generated

DMS renamed to **Dux Shell** in v2.0 (2026-10-20,
`duxlabs-dev/dux-shell`, MIT); config moved to `~/.config/dms/`
(old `DankMaterialShell` paths remain as symlinks), binary still
`dms`. Verified from official docs (duxlabs.dev: managing,
custom-themes, cli-doctor, advanced-configuration) and the
official repo at master `03e5bab`:

- **Custom theme JSON** is officially documented: single-mode
  flat object or `{dark, light}`, 17 required colors
  (`primary` … `outline`), hex `#RRGGBB`, activated via
  `currentThemeName: "custom"` + `customThemeFile`. Studio now
  generates it (partial).
- **`config.d/*.json` drop-ins** take precedence over
  `settings.json`, merge shallowly by top-level key, sparse
  keys only; hand-written files without `configVersion` are
  read against the current format. Studio generates a sparse
  drop-in (theme activation + font family) and never writes
  `configVersion`.
- The full `settings.json` schema stays **internal**
  (`configVersion: 54` on master, ~570 keys in SettingsSpec.js,
  no official schema). `barConfigs` (bar position/zones/widgets)
  is therefore never generated from scratch; read-modify-write
  of an existing config is the only safe route and is not
  implemented yet. `session.json` (state), `dms-colors.json`
  (matugen cache) and plugin files are never generated.

Not verified: anything on a real DMS install (not installed on
hugox) — hot-reload, drop-in precedence and theme reactivity
are from docs/code, live rendering is owner-verified only. No
DMS version is claimed as tested.
