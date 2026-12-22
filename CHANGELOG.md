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
