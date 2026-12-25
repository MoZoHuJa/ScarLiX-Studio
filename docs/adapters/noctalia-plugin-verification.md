# Noctalia Plugin API Verification (guide §9.3, §10, §26)

Verified 2026-12-22 against two sources. Nothing in the Noctalia
plugin scaffold is based on unverified assumptions; claims below
name their evidence. Support is claimed **only for Noctalia 5.8.0**
(the installed binary; upstream docs current at verification time
state plugin APIs 3 through 63, matching 5.8.0's plugin API 63
recorded in `noctalia-verification.md`).

Plugin code was **never executed** during verification: the only
binary invocations were `--version`, `--help` and the offline
`plugins lint` checker, which the help text itself describes as
"Offline tools for plugin authors (no running shell required)".

## Source 1: installed package on hugox

- `noctalia --version` → `noctalia v5.8.0 (v5.8.0)`.
- `noctalia plugins --help` → one subcommand:
  `lint [path ...]` — "Check plugin manifests and cross-check
  declared settings against plugin code". Managing installed
  plugins on a running instance is `noctalia msg plugins` (IPC to a
  live shell; not used here).
- `noctalia plugins lint --help` → reports `plugin.toml` mistakes
  the shell tolerates when loading: unknown keys, wrong-typed or
  out-of-vocabulary values, skipped entries/settings, invalid
  widget gesture actions, `label_key`/`description_key` missing
  from `translations/en.json`; cross-checks declared settings
  against `getConfig()` calls in entries and static modules;
  entries pointing at a missing file or outside the plugin
  directory. A path may be a plugin directory or a directory of
  plugins. Exits 1 on any error-level problem.
- `pacman -Ql noctalia` ships no plugin examples or schemas (only
  assets/templates/translations); the manifest format is therefore
  verified from upstream docs plus lint experiments below.

### Experiments run against the installed 5.8.0 binary

1. A hand-written minimal plugin directory in `/tmp` —
   `plugin.toml` with `id = "scarlix/probe"`, `name`, `version =
   "0.1.0"`, `plugin_api = 3`, one `[[widget]]` entry
   (`entry = "widget.luau"`) with a `[[widget.setting]]` string
   setting `label` (`label_key = "settings.label.label"`),
   `widget.luau` calling `noctalia.setUpdateInterval(1000)`,
   `barWidget.setGlyph("puzzle")` and
   `barWidget.setText(noctalia.getConfig("label"))`, and
   `translations/en.json` with the label key — passed
   `noctalia plugins lint`: "ok, 0 errors, 0 warnings", exit 0.
   The Luau was parsed/cross-checked by lint, not executed.
2. The same directory with `plugin_api = 999` also passed lint
   (exit 0): lint does **not** enforce the supported API range.
   The enable gate does (docs below), so the scaffold emits the
   minimum required level and never relies on lint for API-range
   safety.

The generated scaffold for the sample plugin + system-monitor
widget is golden-fixtured
(`crates/scarlix-adapter-noctalia/tests/fixtures/example-plugin.toml`)
and was lint-checked the same way before release; see the
Milestone E entry in `CHANGELOG.md`.

Not tested: enabling/running any plugin in a live Noctalia
session, hot reload, bar placement, settings GUI, catalog/sources,
desktop widgets, panels, services, launcher providers, layers.

## Source 2: official upstream documentation

- Docs "Plugin Development" (docs.noctalia.dev/noctalia/plugins/development/):
  a plugin is a directory with a static `plugin.toml` manifest and
  one or more Luau entry scripts; optional
  `translations/<lang>.json`; each entry runs in its own isolated
  Luau VM off the UI thread with per-call time budgets; plugins
  are trusted code — installing one is equivalent to running a
  user-owned script.
- Docs "Manifest & Settings"
  (docs.noctalia.dev/noctalia/plugins/development/manifest/):
  root fields `id` (`"<author>/<plugin>"`, globally unique),
  `name`, `version` (exactly `MAJOR.MINOR.PATCH`), `plugin_api`
  (mandatory oldest required level; cumulative; currently
  supported 3 through 63), optional `author`, `license` (defaults
  to MIT), `deprecated`, `icon`, `description`, `tags`,
  `dependencies` (metadata only, does not block enabling).
  Missing `id`/`name`/`version`/`plugin_api` rejects the manifest.
- Entry kinds: `[[widget]]` (bar widget), `[[shortcut]]`,
  `[[launcher_provider]]`, `[[desktop_widget]]`, `[[panel]]`,
  `[[layer]]` (plugin_api ≥ 36), `[[service]]`. Each entry has a
  unique `id`, an `entry` `.luau` file and an optional settings
  schema; entries are addressed `<author>/<plugin>:<entry-id>`.
  Widget gesture defaults need plugin_api ≥ 14, widget
  `hover_highlight` ≥ 34, secret settings ≥ 47 — the scaffold
  uses none of these, so it declares `plugin_api = 3`.
- Settings: plugin-level `[[setting]]` and entry-level
  `[[<entry>.setting]]`, same field schema (`key`, `type` one of
  string/string_list/string_map/bool/int/double/select/file/
  folder/glyph/color, required `label_key`, optional
  `description_key`, `default`, `min`/`max`/`step`, `options`,
  `extensions`, `visible_when`, `advanced`, `secret`). Labels are
  always translation keys; literal `label`/`description` fields
  are rejected. Values are read via `noctalia.getConfig(key)`;
  undeclared keys log a loud warning and return nil.
- Docs "Using Plugins" (docs.noctalia.dev/noctalia/plugins/):
  plugins come from sources (official/community git repos or
  local directories); nothing is active until enabled; enabling
  from a git source materializes into
  `$XDG_STATE_HOME/noctalia/plugins/materialized/`; local
  development plugins can live under
  `$XDG_DATA_HOME/noctalia/plugins/<plugin>/` or a registered
  path source. ScarLiX Studio does none of this automatically.

## Conclusions for the scaffold

- Emitted files: `<plugin-slug>/plugin.toml` (id derived as
  `<author-slug>/<plugin-slug>`, `plugin_api = 3`, one `[[widget]]`
  entry with a `label` string setting), `widget.luau` (static
  glyph + label, `setUpdateInterval` from the descriptor),
  `translations/en.json`, plus the ScarLiX export manifest.
- Universal data providers have **no generated Luau
  implementation**; they are listed as TODO comments in the entry
  script and reported as `partial` in the compatibility report.
  Presentation layout/components beyond glyph+label, descriptor
  settings beyond the label, accessibility metadata and SUDP
  permission declarations have no `plugin.toml` equivalent and
  are reported honestly (`partial`/`unsupported`).
- `plugin.toml` has no permission declarations: Noctalia plugins
  are trusted code. SUDP permissions stay a review aid in Studio,
  not an enforcement mechanism on the target.
- Installation/enabling is a documented manual user action in
  Noctalia (Settings → Plugins, a path source, or
  `$XDG_DATA_HOME/noctalia/plugins/`). Rollback: disable/remove
  the plugin there; Studio never touches live configuration.
- Tested version claim: **5.8.0 only**, scaffold shape only.
  Runtime behavior in a live session remains unverified.

## Update 2026-12-23 (Milestone G): plugin API versioning

Re-verified before implementing: `noctalia --version` on hugox still
reports v5.8.0; upstream manifest documentation
(docs.noctalia.dev/noctalia/plugins/development/manifest/) states
"Noctalia currently supports plugin APIs 3 through 63" and that
`plugin_api` is the mandatory oldest required level, cumulative —
"leave the value unchanged until the plugin adopts a capability
introduced by a newer level"; the v5.8.0 release notes
(noctalia.dev/changelogs/v5.8.0) list "Plugin API version 63".
Real community plugins declaring 13/19/42/52 (owner's 74-project
analysis, 2026-12-23) therefore reflect newer capabilities they use,
not a changed minimum: the scaffold's base-level output correctly
declares 3 and runs on more shells for it.

Studio now makes the level explicit and validated
(`crates/scarlix-adapter-noctalia/src/plugin_api.rs`): default 3,
user-targetable in Widget Studio, refused below 3
(`PLUGIN_API_INVALID`) and above the tested maximum 63
(`PLUGIN_API_UNSUPPORTED`), because lint does not enforce the range
(experiment 2 above). Compatibility assessment claims a range only
for the tested 5.8.0; other target versions report `unknown`.

Experiment repeated 2026-12-23 with the installed binary: scaffold
generated by `dump_scaffold` passed `noctalia plugins lint`
(0 errors, 0 warnings) at `plugin_api = 3`, and again after editing
the manifest to `plugin_api = 42`. Plugin code was not executed,
installed or enabled. Live-session behavior remains unverified.
