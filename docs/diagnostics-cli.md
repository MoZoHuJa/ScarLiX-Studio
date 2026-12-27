# Diagnostics CLI, built-in presets, live preview, WASM sandbox

Added 2026-12-27, inspired by the Starship/Mandara comparison
(`starship-mandara.md` research note). All code is original;
Mandara is GPL-3.0 and no code or assets were taken from it.
The WASM runtime is wasmi 2.x (MIT/Apache-2.0).

## CLI

The same binary opens the GUI with no arguments and runs the CLI
with a subcommand. Every command supports `--json` for scripts
and AI agents; `commands --json` is the machine-readable
catalogue (arguments, mutating flag, risk note).

```sh
scarlix-studio doctor [--dest <dir>] [--json]   # environment, adapters, managed health
scarlix-studio timings [--json]                 # core operation timings (µs)
scarlix-studio explain [topic] [--json]         # what an element/command means
scarlix-studio print-config [--json]            # effective configuration
scarlix-studio commands [--json]                # command catalogue
scarlix-studio preset --list [--json]           # built-in presets
scarlix-studio preset <id> -o <dir> [--force]   # one-command preset
scarlix-studio live-preview status|revert       # preview channel
scarlix-studio wasm test [--json]               # sandbox test plugin
scarlix-studio undo <dir> [--json]              # undo last transactional apply
```

`doctor`, `timings`, `explain`, `print-config`, `commands` and
`preset --list` are read-only.

## Built-in preset, one command

Built-in presets combine the rice templates (cozy-top,
minimal-strip, bottom-dock) and the offline palettes
(violet-night, forest-mist, ember-dusk, ocean-glass,
rose-porcelain, …). Applying writes a rice project directory
(`project.sudp.json`, `rice/rice.json`, `theme/tokens.json`,
`README.md`) through the transactional apply: backup, atomic
writes, rollback on failure, `undo` restores the previous files.
Existing files are refused unless `--force` (CLI) or the approve
checkbox (GUI Preset Studio) is given — the Starship rule. Live
desktop configuration is never touched.

## Live preview

Draft theme/rice changes publish to a preview channel directory
(`$XDG_STATE_HOME/scarlix-studio/preview`, default
`~/.local/state/scarlix-studio/preview`):

- `preview.json` — current payload (tokens + optional rice),
  written atomically with a monotonic revision; a running shell
  can watch this file.
- Starting a session snapshots the previous payload; revert
  restores it byte-for-byte, or removes the preview when none was
  active. A changed snapshot makes revert refuse.
- Publishing validates tokens and rice first; an invalid draft
  never reaches the shell. Nothing writes outside the channel.

GUI: Diagnostics & Tools section (publish draft theme, revert,
status). The generated shell does not watch the channel yet —
that integration is live-session work (point 3).

## WASM plugin sandbox

Plugin manifests may declare runtime kind `wasm` with a `.wasm`
entrypoint. Running a plugin (explicit action only; opening or
validating a project never executes code) uses the wasmi
interpreter with:

- fuel metering (default 1,000,000; hard cap 50,000,000) — an
  infinite loop traps instead of hanging;
- store limits: memory (default 16 MiB, cap 256 MiB), tables,
  instances; grow failure traps;
- no filesystem, network or WASI imports at all — a module
  importing anything except the provided host functions is
  refused before instantiation;
- host functions: `scarlix.log(i32)` (bounded log codes) and
  `scarlix.metrics_cpu_permille() -> i32`, the latter only when
  the manifest declares `system.metrics.read`. Other declared
  permissions are reported as unsupported, never silently
  honoured;
- module size cap 8 MiB, multi-memory and memory64 disabled.

A plugin exports `scarlix_run() -> i32`. The built-in test plugin
(`scarlix-studio wasm test`, GUI Diagnostics & Tools) logs code 7
and returns 42. GUI can also run a user-chosen `.wasm` file with
an explicit metrics-permission toggle.
