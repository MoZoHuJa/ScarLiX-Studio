# ScarLiX Studio

Open, extensible desktop customization and development platform for Linux
(Wayland). Design, develop, validate, preview, package and export desktop
customization projects — themes, widgets and plugins — without tying the
project model to one compositor or shell.

> Status: **Milestones N/O/P/Q/R complete in code** (Shell/Rice Studio rice editor for Noctalia/niri incl. compositor layer, preset packages with allowlist validation, local gallery, dotfiles export, Caelestia/Waybar/own-Quickshell targets, DMS honestly unknown, and dotfiles rice import; G–M uploaded to GitHub as commit 4a1544a, N–R upload awaits a separate owner decision). SUDP 1.0 schemas, a sample
> theme project, a zero-dependency fixture validator and the Rust core
> crate (`crates/scarlix-core`: manifest + theme token model,
> validation, project create/open/save with atomic writes, migration
> registry) exist and are tested on the target machine (CachyOS;
> niri 26.04 and Noctalia 5.8.0 are installed there; the machine has
> two accounts, one running COSMIC and the owner's running
> niri + Noctalia). The Tauri 2 + Svelte 5 shell provides
> environment diagnostics, project create/open/save with an
> unsaved-changes indicator and recent projects, a Theme Studio token
> editor (metadata-driven fields, backend validation, labelled token
> preview) and a two-stage theme export (deterministic plan with diff,
> apply only after explicit overwrite approval) over narrow typed
> commands. The Adapter SDK
> (`crates/scarlix-adapter-sdk`: manifest, capabilities, compatibility
> reports, contract checks) ships with a built-in Noctalia adapter
> (`crates/scarlix-adapter-noctalia`) exporting a verified custom
> palette format (tested against Noctalia 5.8.0 only; see
> `docs/adapters/noctalia-verification.md`) and an example community
> adapter; the debug binary builds on the target machine. Milestone E
> adds the universal widget descriptor and plugin manifest models
> (schemas, core validation, samples), a safe universal widget export
> and a verified Noctalia plugin scaffold export (plugin.toml + Luau
> entry, inert text only — Studio never executes, installs or enables
> plugin code; see `docs/adapters/noctalia-plugin-verification.md`),
> and lazy-loaded Widget/Plugin Studio editors (Monaco is not in the
> initial bundle). Milestone F adds an optional AI Engine
> (OpenAI-compatible local/cloud provider, keys only from an
> environment variable, exact-request preview + per-request consent,
> validated theme proposals that are never auto-applied; see
> `docs/ai/README.md`) and a Package Manager (deterministic
> `.tar.gz` packages with checksum manifests, inspect without
> extraction, plan/apply install/uninstall into a user directory;
> see
> `docs/packages/README.md`). The GUI was first verified by the owner
> on 2026-12-22 in his own niri session on CachyOS (Wayland,
> linux/x86_64): ScarLiX Studio 0.1.0 rendered the Adapter Manager,
> AI Assistant, Package Library and Widget & Plugin Studio sections,
> detected Noctalia 5.8.0 as the tested version, and showed the
> Midnight sample as a valid SUDP project. Live Noctalia palette/plugin
> behavior, any real AI endpoint and release bundling are not yet
> verified; see `docs/development/environment.md`. Milestone G adds
> Noctalia plugin API versioning (the scaffold declares the oldest
> required `plugin_api` level, default 3, explicitly targetable and
> validated against the tested 3..=63 range of Noctalia 5.8.0;
> untested target versions report `unknown`, never a guess) and a
> transactional apply pipeline for every export/install/uninstall
> (backup before the first write, rollback on mid-apply failure,
> undo of the last apply, managed-path manifest and a read-only
> doctor; see `docs/decisions/ADR-006-transactional-apply.md`).
> Milestone H adds Noctalia version detection with a declared
> support range (exactly the tested 5.8.0; untested versions warn
> instead of guessing), schema-driven adapter options (the adapter
> declares typed fields; Studio renders search / changed-only /
> diff / try-before-save forms and the backend validates), provenance
> headers and rendered-config validation for generated files, a
> plugin release checklist (plugin.toml/catalog.toml version sync,
> thumbnail/README/translations, declared dependencies, review
> rules), and a GUI redesign that themes the shell itself from the
> active project's tokens with a split reference-vs-draft preview.
> The redesigned GUI still awaits owner verification. Milestone I
> adds capture/diff of the live Noctalia appearance from verified
> sources only (custom palette file; built-in/community/wallpaper
> palettes report unknown instead of guessing), "theme from my
> desktop" snapshots into SUDP projects, appearance-only import
> validation (command/exec/script/autostart keys rejected),
> sanitized package export (personal paths shortened, secrets,
> tokens, autostart commands and machine ids removed, with a
> findings report and a "what is never tracked" checklist), and a
> local-only catalog with large palette cards, split comparison,
> color/dark filters, a trust model, and try-live-in-Studio with
> revert kept strictly separate from planned package install; see
> `docs/capture/README.md`. Live capture and the new GUI sections
> still await owner verification in his session. Milestone J adds
> the Theme Engine runtime: palette generation from a wallpaper
> (own minimal PNG/PPM/BMP decoder over the existing flate2 —
> JPEG/WebP and interlaced PNG are refused with a named limit,
> dominant-color input is the fallback), six offline seed
> palettes and five named modes (Midnight, Daylight, Vivid,
> Velvet, Porcelain), split before/after preview with contrast
> checks, atomic dark/light specialisation of the whole token set
> (topbar quick switch; Studio restyles itself), declarative
> export formats (colors.json read/write of all 29 tokens,
> base16/Stylix scheme YAML, presets.json import; COSMIC stays
> `unknown` until its format is verified from an official
> source), and Noctalia dark/light/both palette variants through
> the same transactional plan/apply pipeline; see
> `docs/theme/README.md`. The new GUI sections still await owner
> verification. Milestone K adds package-manager sources,
> lockfiles and trust: git/local sources with `catalog.toml`
> catalogs read offline (the Noctalia community-plugins source is
> a definition only — nothing downloads automatically, refresh is
> the single explicit network step), plugin install as
> plan/apply into the Studio library with per-plugin license,
> declared dependencies and the unsandboxed-Luau warning (Studio
> never enables or executes plugin code), component lockfiles
> pinning exact source commits under `author.name` ids with
> stable/rolling channels, trust levels (native with explicit
> acknowledgement, sandboxed for data only — refused honestly
> for code, try-then-promote staging), HMAC-SHA256 package
> signing implemented in core (shared-key proof, not a public
> publisher identity; no Ed25519 dependency is bundled; the key
> comes only from an environment variable), and an install-root
> doctor with rollback to the pre-Studio state; see
> `docs/packages/README.md`. Live network refresh and the new
> GUI sections still await owner verification.
> Milestone L adds shell switching (runtime descriptors, lockfile,
> readiness probe, automatic rollback, dry-run + guard confirmation;
> ADR-007, `docs/shell-switching/`), a second adapter for Caelestia
> (sparse `shell.json` export from verified documented keys, optional
> per-monitor override; colors stay `unknown` because the scheme is
> dynamic upstream and no version is tested yet) and a DMS adapter
> skeleton (verified runtime/IPC descriptor; settings export refused
> as `unknown` until verified on a real install), the capability ×
> adapter support matrix with multi-shell plugin assessment, and
> profile composition by domain with bundles/aspects and user
> keybinds that survive theme/shell changes. Milestone M adds
> desktop modes (Gaming/Focus/Presentation with freeze-vs-stop
> semantics, clean teardown and a verified niri overlay-config
> technique; `docs/modes/`), the widget layer under the shell
> (color as a token role, template gallery, pure logic→render-model
> evaluation, theme watching), the AI agent interface (agent-info
> discovery, parameter bounds, verify → diff → hash-bound approval
> → apply; `docs/ai/`), dotfiles import (stow, dotdrop,
> presets.json, Nix modules, Chezmoi — read-only scan, license
> audit, machine-specific highlights, appearance-only gate, import
> into a project only; `docs/import/`), and Display Deck display
> profiles (canvas with snapping/collisions/Identify, per-output
> mode/refresh/scale/rotation/VRR, auto-revert guard for risky
> changes, verified niri KDL export + temporary-apply plan;
> `docs/display/`, `docs/adapters/niri-verification.md`). M6
> (session as a product) is a documented proposal only
> (`docs/session/`), not implemented. Live mode entry, live display
> discovery/apply and the new GUI sections still await owner
> verification; notification suppression, shell visibility and
> Identify on real outputs remain `unknown`.

## Principles

- **Universal project, native output:** users author a portable project
  model; adapters produce native artifacts.
- **Capability-based portability:** portability is measured per feature,
  never as a broad yes/no claim.
- **Safe by default:** generated code is inspected and validated before it
  can be installed or executed. No silent system mutation — every install,
  overwrite or service change requires an explicit user action.
- **Offline-capable core, optional AI:** editing, validation and local
  export work without cloud services; no core workflow depends on an AI
  provider.

The core architectural rule:

> ScarLiX Studio owns the universal project model. Adapters own
> target-specific translation. The core never assumes that two desktop
> environments share the same plugin API or capabilities.

## Layout

```text
crates/     Rust workspace: scarlix-core (model, storage, theme
            engine, AI, packages, shell switching, profiles),
            adapter SDK, Noctalia/Caelestia/DMS adapters
src/        Svelte 5 frontend; src-tauri/ desktop shell + commands
schemas/    JSON Schemas: SUDP, theme, adapter, widget, plugin, package
examples/   Sample theme/widget/plugin and example community adapter
scripts/    Zero-dependency fixture validator (bootstrap tooling)
tests/      Validator tests (node --test)
docs/       Architecture, ADRs, adapters, AI, packages, capture, theme,
            security, modes, display, import, session (proposal)
```

The planned application layout (Tauri 2 + Svelte 5 + Rust workspace) is
described in `docs/architecture/overview.md`.

## Validate the sample project

Requires Node.js >= 22. No dependencies to install.

```bash
npm test
npm run validate -- examples/themes/midnight
```

The placeholder app icons under `src-tauri/icons/` are generated
artifacts; a fresh clone regenerates them before a Tauri build:

```bash
python3 scripts/generate-icons.py
```

## Roadmap

Milestones A–F (Foundation → SUDP → Theme Engine → Adapter SDK/Noctalia →
Widgets/Plugins → AI/Packages) follow the ScarLiX Studio Technical
Architecture, Engineering and SDK Implementation Guide v0.1.0;
Milestones G–M follow the owner's repository analysis plan
(safe apply, adapter 2.0, capture/catalog, theme runtime, package
trust, shell switching, modes/widgets/AI/import/display). M is the
last planned milestone. The first integration target is Noctalia on
niri; its palette and plugin formats were verified against the
installed Noctalia 5.8.0 before the adapter code was written (see
`docs/adapters/`), and the GUI has since run in the owner's niri
session. Next steps are the owner's decisions: live verification
(Noctalia palette/plugin, modes,
display discovery), a real AI endpoint and release bundling.

## License

ScarLiX Studio is released under the [MIT License](LICENSE).
Copyright (c) 2026 Morena / ScarLiX Studio. Third-party targets
(Noctalia, Caelestia, Quickshell, Waybar, niri, DMS) keep their own
licenses; Studio adapters use only their documented file formats and
ship no upstream code or assets.
