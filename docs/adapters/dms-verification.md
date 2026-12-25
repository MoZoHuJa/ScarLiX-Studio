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
