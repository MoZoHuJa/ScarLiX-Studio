# ScarLiX Studio

Open, extensible desktop customization and development platform for Linux
(Wayland). Design, develop, validate, preview, package and export desktop
customization projects — themes, widgets and plugins — without tying the
project model to one compositor or shell.

> Status: **Milestone F complete in code.** SUDP 1.0 schemas, a sample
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
> signature metadata is reported, not verified; see
> `docs/packages/README.md`). The GUI was first verified by the owner
> on 2026-12-22 in his own niri session on CachyOS (Wayland,
> linux/x86_64): ScarLiX Studio 0.1.0 rendered the Adapter Manager,
> AI Assistant, Package Library and Widget & Plugin Studio sections,
> detected Noctalia 5.8.0 as the tested version, and showed the
> Midnight sample as a valid SUDP project. Live Noctalia palette/plugin
> behavior, any real AI endpoint and release bundling are not yet
> verified; see `docs/development/environment.md`.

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
            engine, AI, packages), adapter SDK, Noctalia adapter
src/        Svelte 5 frontend; src-tauri/ desktop shell + commands
schemas/    JSON Schemas: SUDP, theme, adapter, widget, plugin, package
examples/   Sample theme/widget/plugin and example community adapter
scripts/    Zero-dependency fixture validator (bootstrap tooling)
tests/      Validator tests (node --test)
docs/       Architecture, ADRs, adapters, AI, packages, security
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
Architecture, Engineering and SDK Implementation Guide v0.1.0. The first
integration target is Noctalia on niri; its palette and plugin formats
were verified against the installed Noctalia 5.8.0 before the adapter
code was written (see `docs/adapters/`), and the GUI has since run in
the owner's niri session. Next verification steps are live Noctalia
palette/plugin behavior, a real AI endpoint and release bundling.

## License

Not yet decided. No license grant is made by this repository until a
`LICENSE` file is added by the project owner.
