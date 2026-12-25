# Changelog

All notable changes to ScarLiX Studio will be documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/),
and the project adheres to semantic versioning.

## [Unreleased]

### Verified

- GUI launch verified by the owner on 2026-12-22 in his niri session
  on CachyOS (Wayland, linux/x86_64): ScarLiX Studio 0.1.0 rendered
  the Adapter Manager, AI Assistant, Package Library and Widget &
  Plugin Studio sections, detected Noctalia 5.8.0 as the tested
  version, and showed the Midnight sample as a valid SUDP project.
  Live Noctalia palette/plugin behavior, real AI endpoints and
  release bundling remain unverified. (Earlier entries below record
  the state at the time they were written.)

### Added

- Milestone M (2026-12-23): Modes, widgets, AI, import and
  display — the last planned milestone; GitHub upload of G–M
  awaits a separate owner decision, nothing was uploaded.
  M1: desktop modes Gaming/Focus/Presentation with explicit
  freeze (SIGSTOP, reversible) vs stop (SIGTERM, per-PID
  confirmation) semantics, no process actions by default, exact
  PIDs only, dry-run guard, clean reverse teardown, and the
  overlay-config technique verified against installed niri 26.04
  (`include optional=true`, live-reload, `niri validate` probe;
  Studio writes only its own overlay file transactionally, the
  include line is a one-time manual step). Notification/shell
  intent stays `unknown` (no verified binding). M2: widget layer
  under the shell — color as a token role (raw hex rejected),
  layer/anchor placement (background/bottom only), six-template
  gallery with perf-class estimate, pure logic→render-model
  evaluation, theme-watching model; no foreign code ever runs.
  M3: AI agent interface — `agent-info` discovery, parameter
  bounds enforced (unknown operations/parameters refused),
  verify (validator + 4.5 text-contrast floor) → diff → approval
  bound to the proposal content hash → apply into the normal save
  flow; keys environment-only, mock providers in tests. M4:
  dotfiles import for stow, dotdrop, presets.json, Nix modules
  and Chezmoi — read-only bounded scan, license audit (missing
  stays unknown), machine-specific highlights (home paths,
  monitor names, hostname, username), appearance-only gate with
  scripts excluded, import into a project only through the
  transactional pipeline. M5: Display Deck — canvas with drag,
  snapping, collision detection, Identify, Center/Reset and a
  per-output panel (enabled/resolution/refresh/scale/rotation/
  position/VRR) in the warm-dark reference style; validation
  refuses all-displays-off, risky changes (mode/scale/transform/
  enabled) carry the auto-revert guard, and the persistent KDL
  export + temporary `niri msg output` argv plan come from
  verified interfaces (`docs/adapters/niri-verification.md`).
  Live output discovery and Identify on real outputs are
  `unknown`; APPLY validates/exports and demonstrates the guard,
  it does not change real displays. M6: session-as-a-product is
  a documented proposal only (`docs/session/`), not implemented.
  cargo test --workspace 218/218 (was 183/183), clippy/fmt clean,
  npm 17/17 (was 13/13), svelte-check 0/0, frontend and Tauri
  debug builds green, binary at `/tmp/scarlix-studio`. The new
  GUI sections, live mode entry and live display behavior are
  not yet owner-verified.

- Milestone L (2026-12-23): Shell switching and a second adapter.
  L1: shell runtime types/descriptors, switch lockfile with stale
  detection, readiness probing, automatic rollback on readiness
  failure (stop target by exact PID, restart + re-probe previous),
  dry-run by default and a guard flag — a running shell is never
  stopped without explicit UI confirmation, only the exact recorded
  PID is ever signalled, and tests use mock process control only
  (ADR-007). Shell-agnostic actions resolve only when the vendor
  binding is verified from official sources. Picker UI with large
  cards, split now/target comparison themed from the project tokens,
  dry-run plan and confirmation guard. L2: Caelestia adapter
  (sparse `shell.json` export using only keys verified from the
  official README, optional per-monitor override; GPL upstream used
  as format target only, no code; colors `unknown` because the
  scheme is dynamic, no version tested) and a DMS adapter skeleton
  (runtime/IPC verified from official docs; settings export refused
  as `unknown` until verified on a real install), plus the
  capability × adapter support matrix and multi-shell plugin core
  assessment in the SDK. L3: profile composition by domain with
  priority/provenance/conflict reporting, bundles/aspects, and user
  keybinds (chord → shell-agnostic action) that always win over
  theme/shell defaults and are provably untouched by appearance
  changes; composed profiles export through the transactional
  pipeline. cargo test --workspace 183/183 (was 159/159). Live shell
  switching, Caelestia/DMS on a real install and the new GUI section
  are not yet owner-verified.

- Milestone K (2026-12-23): Package manager sources, lockfile,
  trust. K1: git/local-directory source definitions with
  `catalog.toml` + `plugin.toml` catalog reading (offline,
  read-only, tolerant index shapes; the plugin's own manifest is
  authoritative for its per-plugin license and declared
  dependencies, and a missing license stays unknown — never
  defaulted to MIT); the Noctalia community-plugins source ships
  as a definition only, nothing is downloaded automatically, and
  the single network operation (explicit refresh: HTTPS
  clone/fetch, no embedded credentials, fast-forward only) needs
  explicit user approval in the UI. Installing a plugin is an
  explicit plan/apply into the Studio library with the
  unsandboxed-Luau warning and per-plugin license; Studio never
  enables or executes plugin code. K2: component lockfiles
  pinning exact source commits under namespaced `author.name`
  ids, embedded in the package manifest at export, with
  stable/rolling channels (rolling still records the exact
  installed commit) and offline lockfile-vs-catalog checks
  (pinned / update-available / missing / license-changed). K3:
  trust levels — native (explicit unsandboxed acknowledgement),
  sandboxed (data-only; refused with the limit named for Luau
  code Studio cannot sandbox), try-then-promote staging with
  promote/discard; HMAC-SHA256 package signing implemented in
  core (RFC 4231 vectors; no Ed25519 dependency is bundled, so
  no public-key claim — HMAC proves shared-key possession, not
  publisher identity; key only from an environment variable,
  never stored; failed verification blocks install);
  install-root doctor and plan/apply rollback to the pre-Studio
  state over the transactional pipeline (recorded files only,
  unmanaged files untouched, removals backed up/undoable).
  cargo test --workspace 159/159 (was 147/147). Live network
  refresh, enabling a plugin in Noctalia and the new GUI sections
  are not yet owner-verified.
- Milestone J (2026-12-23): Theme Engine runtime and exporters.
  J1: palette generation from a wallpaper, six built-in offline
  seed palettes or hand-entered dominant colors, in five named
  modes (Midnight/Daylight/Vivid/Velvet/Porcelain), own
  implementation throughout — histogram dominant-color extraction,
  HSL derivation with contrast guarantees (text >= 7:1), split
  before/after preview with seeds/shares/contrast, applying only
  replaces the draft (writing stays in the transactional
  plan/apply pipeline; Studio restyles itself from the draft).
  Image decoding is an own minimal decoder over the existing
  flate2 (non-interlaced PNG incl. palette/gray/RGBA, PPM, BMP);
  JPEG/WebP and interlaced PNG are refused with a named limit and
  the dominant-color input is the fallback — no new dependency,
  no bundled or downloaded wallpapers/assets. J2: declarative
  formats from all 29 tokens — colors.json read/write (round-trip
  exact, partial/flat forms fallback-filled and reported),
  base16/Stylix scheme YAML read/write with a documented slot
  mapping, presets.json import (appearance-only gate, split
  preview); COSMIC export stays `unknown` and is refused until
  its format is verified from an official source. J3: atomic
  dark/light specialisation of the whole token set (same-variant
  is a verbatim no-op), topbar quick switch, split dark/light
  preview, and Noctalia palette export in dark/light/both
  variants (default both; format v2 dark/light is verified
  evidence, derived side is labelled, on_* chosen by contrast).
  cargo test --workspace 147/147 (was 133/133). Live Noctalia
  light-mode behavior and the new GUI sections are not yet
  owner-verified.
- Milestone I (2026-12-23): Capture, sanitized export and local
  catalog. I1: read-only capture of the live Noctalia appearance
  from verified sources only (config dir resolution, `[theme]`
  keys, custom palette JSON v2 with the inverse export mapping);
  built-in/community/wallpaper palettes, legacy and newer palette
  formats report unknown instead of guessing; per-token diff
  against the open profile; "theme from my desktop" snapshot into
  a SUDP project with provenance and no license assumed;
  appearance-only import validation rejecting
  command/exec/script/autostart keys and secrets at any depth.
  I2: package export sanitizes text payloads before checksumming
  (home paths shortened to ~/…, secret/token/autostart/machine-id
  data removed or redacted, findings reported, clean files keep
  their exact bytes) with a "what is never tracked or exported"
  checklist in the UI and `docs/capture/README.md`. I3: local-only
  catalog (project dirs, library dirs, packages, bundled sample;
  nothing downloaded) with CozyTile-style cards — large palette
  previews, split current-vs-card comparison, author/version/
  license/dependencies/permissions/isDark/dominant color, search +
  hue + dark/light filters, an honest trust model (own /
  local-unverified / unknown-author; signatures still unverified)
  and try-live-in-Studio with revert kept separate from planned
  package install. cargo test --workspace 133/133 (was 112/112).
  Live capture in the owner's session and the new GUI sections are
  not yet owner-verified.
- Milestone H (2026-12-23): Noctalia adapter 2.0, schema-driven
  SDK and a GUI redesign. H1: detected Noctalia version is assessed
  against the declared support range — exactly the tested 5.8.0 —
  with an explicit warning for untested versions and no invented
  plugin-API range for them. H2: adapters declare options as a
  schema (typed fields, groups, descriptions, defaults, ranges,
  choices); Studio renders the form with search, "changed only",
  default-vs-chosen diff and a backend-validated try-before-save
  preview. The Noctalia schema covers palette name, terminal
  colors, the dark-only variant reality and the required plugin
  API level; chosen options are recorded in the export manifest.
  H3: provenance headers / include wrappers for generated files
  and rendered-config validation before planning/applying (JSON
  fully parsed, TOML structurally checked, honestly labelled).
  H4: plugin release checklist in Plugin Studio — plugin.toml /
  catalog.toml version sync, thumbnail/README/translations,
  declared dependencies, license/description and review rules over
  entry text (nothing executed). GUI: the shell themes itself from
  the active project's SUDP tokens, with a topbar, section rail,
  rounded panels, one accent, large controls and a split
  reference-vs-draft theme preview. cargo test --workspace 112/112
  (was 94/94). The redesigned GUI is not yet owner-verified.
- Milestone G (2026-12-23): Noctalia plugin API versioning and
  transactional apply. `plugin_api` is the oldest level a plugin
  requires (cumulative levels; real plugins declare 13/19/42/52
  because they use newer capabilities). The scaffold still defaults
  to the minimum level 3 — everything it emits is base-level — but
  the level is now explicitly targetable in Widget Studio and
  validated against the verified 3..=63 range of Noctalia 5.8.0
  (`PLUGIN_API_INVALID` below 3, `PLUGIN_API_UNSUPPORTED` above 63;
  `noctalia plugins lint` does not enforce the range, Studio does).
  Compatibility assessment for untested Noctalia versions reports
  `unknown` instead of guessing a mapping. Scaffold re-verified
  offline with the installed 5.8.0 binary at plugin_api 3 and 42
  (`noctalia plugins lint`: 0 errors, 0 warnings; plugin code never
  executed).
- Transactional apply pipeline (ADR-006) for theme export, adapter
  exports (Noctalia palette, plugin scaffold) and package
  install/uninstall: replaced/deleted files are backed up to
  `<dest>/.scarlix-backups/<tx-id>/` before the first write, a
  mid-apply failure rolls the destination back, the last apply can
  be undone (refused with `TX_UNDO_CONFLICT` when a file changed
  since apply), and a managed-path manifest
  (`.scarlix-managed.json`) plus a read-only doctor report
  ok/missing/modified/unmanaged paths. Overwrite approval from
  ADR-004 is unchanged. UI shows transaction id with Undo/Doctor
  after every apply. cargo test --workspace 94/94 (was 80/80).

- Milestone A bootstrap: repository skeleton, architecture overview,
  ADR-001…ADR-005, development environment inspection.
- SUDP 1.0 project manifest JSON Schema (`schemas/sudp/project-1.0.0.json`)
  and theme token schema (`schemas/theme/tokens-1.0.0.json`).
- Sample theme project `examples/themes/midnight`.
- Zero-dependency SUDP fixture validator with tests (`npm test`).
- Rust workspace with `crates/scarlix-core`: SUDP manifest and theme
  token models with semantic validation mirroring the schemas
  (11 tests, clippy/fmt clean, verified on CachyOS target machine).
- Tauri 2 + Svelte 5 + Vite application shell (`src/`, `src-tauri/`):
  narrow typed commands (`app_get_environment`,
  `sudp_validate_manifest`, `sudp_sample_manifest`,
  `theme_sample_tokens`), capabilities limited to `core:default`,
  home screen with diagnostics, palette preview and validation state.
  Verified on the target machine: frontend build, svelte-check clean,
  cargo test 16/16, clippy/fmt clean, debug binary builds
  (`tauri build --debug --no-bundle`). GUI launch and bundling are
  not yet verified.
- Milestone B completion: project filesystem layer in `scarlix-core`
  (create refusing non-empty directories, open with full validation
  and unknown-field round-trip, save validating before atomic
  temp+rename writes, traversal/symlink-escape refusal), minimal
  migration registry (empty for format 1.0, foreign majors rejected
  with `UNSUPPORTED_FORMAT_VERSION`), Tauri commands
  `project_create/open/save/validate/get_summary`, and UI for
  new/open/recent projects with summary, palette and an
  unsaved-changes indicator. No token editor (Milestone C), no
  Noctalia adapter (D), no autosave.
- Milestone C Theme Engine: editor token metadata in `scarlix-core`
  as the single source of truth, canonical deterministic token
  serialization (also used when saving projects), two-stage universal
  theme export per ADR-004 (`theme/tokens.json` + `scarlix-export.json`
  manifest with SHA-256 content hashes, no absolute paths or
  timestamps; plan shows create/replace/unchanged and per-token diff,
  apply re-validates hashes, refuses stale/altered plans and requires
  explicit approval before replacing files, atomic writes confined to
  the destination), Tauri commands
  `theme_get_token_metadata/theme_validate/theme_plan_export/theme_apply_export`,
  and a Theme Studio UI (color/number/text fields from metadata,
  backend validation issues at fields, labelled mock preview via CSS
  variables, export plan/diff with overwrite confirmation). No
  Noctalia adapter yet (Milestone D); exported format is the universal
  SUDP theme, not a target format.
- Milestone D Adapter SDK + Noctalia: `scarlix-adapter-sdk` crate
  (adapter manifest model + JSON Schema, capability vocabulary,
  compatibility status/report, synchronous `DesktopAdapter` trait,
  built-in registry, contract test harness), built-in Noctalia
  adapter exporting a custom palette (format version 2, dark
  variant, 15 roles + derived terminal colors) verified against
  the installed Noctalia 5.8.0 binary and official docs
  (`docs/adapters/noctalia-verification.md`; golden fixture accepted
  by `noctalia theme --theme-json`), example community adapter
  passing the contract checks, Tauri `adapter_*` commands, Adapter
  Manager UI with compatibility report, and export-target selection
  in Theme Studio. Export still never writes into live target
  configuration; GUI launch and bundling remain unverified.
- Milestone E Widgets and Plugins: universal widget descriptor and
  plugin manifest JSON Schemas (`schemas/widget/`, `schemas/plugin/`)
  with Rust models/validation in `scarlix-core` (allowlisted data
  providers with exact permission matching, binding checks, refresh
  ranges, command-execution keys rejected; entrypoint path/extension
  checks, permission vocabulary), sample system-monitor widget and
  example plugin manifest, permission vocabulary with descriptions,
  universal widget export and a Noctalia plugin scaffold export
  (`plugin.toml` + static Luau bar-widget entry + translations,
  plugin_api 3) through the ADR-004 plan/apply flow, verified
  against the installed Noctalia 5.8.0 `plugins lint` and official
  docs (`docs/adapters/noctalia-plugin-verification.md`), widget
  compatibility report, Tauri `widget_*`/`plugin_*`/`permissions_list`
  commands, lazy-loaded Widget/Plugin Studio UI with Monaco editor
  (initial bundle stays small; Monaco chunks load on demand),
  diagnostics, permissions viewer and mock widget preview, and the
  isolated plugin testing strategy (`docs/security/plugin-testing.md`).
  Plugin code is never executed, installed or enabled by Studio;
  GUI launch, live Noctalia behavior and bundling remain unverified.
- Milestone F AI and Packages: AI provider abstraction in
  `scarlix-core` (`ai.rs`: synchronous `AiProvider` trait, one
  OpenAI-compatible blocking HTTP client via ureq/rustls for local
  and cloud endpoints, API keys read only from a named environment
  variable and never stored, cloud requires HTTPS, key over
  non-loopback HTTP refused, timeouts and response-size caps,
  secret/home-path redaction, exact-request preview and per-request
  consent before anything is sent, theme proposals parsed and
  validated with the existing theme validator and never
  auto-applied; tests only against a mock provider and a loopback
  mock HTTP server, no real cloud calls), package manager in
  `scarlix-core` (`package.rs`: package manifest schema
  `schemas/package/`, deterministic `.tar.gz` export with SHA-256
  checksums, inspect without extraction refusing traversal,
  absolute paths, symlink/link entries and checksum mismatches,
  plan/apply install into a user directory with an install record,
  uninstall deleting only recorded files with separate approval
  for modified files, signature metadata reported as unverified),
  Tauri `ai_*`/`package_*` commands, AI Assistant UI (provider
  configuration without key storage, consent preview, proposal
  review with diff) and Package Library UI (export, inspect,
  install/uninstall plan display and approval), and documentation
  in `docs/ai/` and `docs/packages/`. Real AI endpoints, GUI launch
  and bundling remain unverified.
