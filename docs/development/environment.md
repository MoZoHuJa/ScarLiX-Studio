# Development Environment Inspection

Inspected 2026-12-20 before any dependency installation, per guide §0.2/§22.
Two environments matter: this build workspace, and the target development
machine (CachyOS), which had **not** been inspected yet at that point.

## This workspace (Muse VM)

| Item | Finding |
|---|---|
| OS | Ubuntu 24.04.5 LTS, x86_64, headless (no Wayland/X session, no compositor) |
| CPU / RAM / disk | 4 cores, 7.8 GiB RAM, 148 GiB free |
| git | 2.43.0 (no user identity configured — no commits made) |
| Node.js / npm | v24.22.1 / 10.9.4 |
| Bun | 1.4.4 |
| pnpm | **missing** (guide layout assumes pnpm workspace) |
| Rust / Cargo / rustup | **missing** |
| C toolchain | gcc/g++/pkg-config present |
| WebKitGTK 4.1 / GTK 3 dev | **missing** (`pkg-config webkit2gtk-4.1` not found; only runtime `libgtk-3.so.0`) |
| Existing ScarLiX Studio repo | none found locally |

## Tauri 2 prerequisites — not satisfied here

Tauri 2 on Linux needs Rust stable and WebKitGTK 4.1 development libraries.
On Ubuntu 24.04 that is (official Tauri Linux prerequisites):

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
# plus Rust via rustup (https://rustup.rs), not the distro package
```

Notes specific to this workspace:

- The VM is headless: a Tauri GUI cannot be launched or visually tested
  here. `cargo check`/`cargo test` and frontend builds are verifiable;
  launching the app is not. GitHub Actions (ubuntu-22.04+) is the guide's
  recommended route for full Tauri builds.
- System packages installed in this VM do not persist across VM
  replacement; a rustup install under `$HOME` does persist.
- The target machine (CachyOS) uses different package names
  (`webkit2gtk-4.1`, `base-devel`, `openssl`, `librsvg`, …) and is where
  Noctalia integration must eventually be verified against the installed
  upstream version. Nothing about Noctalia's schema, CLI or paths is
  assumed anywhere in this repository.

## What was done without installing anything

Repository skeleton, ADRs, SUDP 1.0 + theme token JSON Schemas, sample
theme project, and a zero-dependency Node fixture validator with tests
(`npm test`). The validator is bootstrap/CI tooling only; the canonical
validator will live in the Rust core (guide §3.1) and must agree with the
schemas.

## Pending decision (owner approval required)

1. Install Rust via rustup into `$HOME` here and bootstrap the Rust core
   crate + SUDP model with `cargo test` (Milestone B core), deferring the
   Tauri shell until WebKitGTK is available (CI or target machine); or
2. additionally apt-install the WebKitGTK dev packages in this VM and
   bootstrap the full Tauri 2 + Svelte 5 shell here (build-verifiable,
   not launch-verifiable, system packages ephemeral); or
3. bootstrap on the CachyOS target machine instead, after inspecting
   it (guide §22 diagnostic commands).

## Update 2026-12-22: target machine inspected, core built there

SSH access to the target machine (`hugox`, CachyOS) was established via
Tailscale with a dedicated no-sudo `muse-dev` user. Verified there:
CachyOS x86_64, kernel 6.18.67-1-cachyos-lts, 8 cores, 13 GiB RAM,
356 GiB free; niri 26.04 and noctalia 5.8.0 installed (but not the
running session — see the COSMIC correction below);
webkit2gtk-4.1 2.54.5, base-devel, openssl, librsvg present. The owner
then installed rust 1.100.1, nodejs 26.15 and npm 12.2.3 system-wide
(pnpm still missing). The repository lives at `~/scarlix-studio` on
hugox; `cargo test` (11 tests), `cargo clippy`, `cargo fmt --check`
and `npm test` (9 tests) all pass there.

## Update 2026-12-22 (later): Tauri + Svelte shell built on hugox

The application shell was bootstrapped on hugox with npm (pnpm still
missing): Svelte 5.63.0, Vite 7.3.8, @sveltejs/vite-plugin-svelte
6.2.4, TypeScript 5.9.3, svelte-check 4.8.2, @tauri-apps/api 2.13.0,
@tauri-apps/cli 2.13.1; Rust side tauri 2.13.1, tauri-build 2.8.1.
Plain Vite SPA instead of SvelteKit: a local desktop shell needs no
routing or SSR in the MVP. Verified on hugox: `npm run build` OK,
`svelte-check` 0 errors/0 warnings, `npm test` 9/9,
`cargo test --workspace` 16/16 (11 core + 5 commands), clippy and
`cargo fmt --check` clean, and `npx tauri build --debug --no-bundle`
produced `target/debug/scarlix-studio` (190 MB debug binary).
Not verified: launching the GUI in the owner's desktop session and
bundled packages (AppImage/deb/rpm). npm reported one blocked
install script (esbuild postinstall) under its allowScripts policy;
the frontend build worked regardless via the platform package.

## Correction 2026-12-22: current session on hugox is COSMIC

The owner clarified that on hugox the user Hugo is currently logged
in with **COSMIC** for easier control. Niri and Noctalia are installed
but are not the running session, so any GUI verification there would
be under COSMIC, and Noctalia integration cannot be exercised live
until a Niri/Noctalia session is actually running. Nothing in Hugo's
account or session was touched; all work happens in the `muse-dev`
account over SSH.

## Update 2026-12-22 (Milestone B): project create/open/save

Project filesystem layer in `scarlix-core` (`storage.rs`: create
refusing non-empty directories, open with full validation and
unknown-field round-trip, save validating before atomic temp+rename
writes, traversal/symlink-escape refusal; `migration.rs`: registry
empty for format 1.0, foreign majors rejected with
`UNSUPPORTED_FORMAT_VERSION`), Tauri commands
`project_create/open/save/validate/get_summary`, and UI for
new/open/recent projects with summary, palette and an
unsaved-changes indicator (explicit save only, no autosave, no token
editor). Verification results are recorded in the changelog/report
for this slice; GUI launch in the COSMIC session and bundling remain
unverified.

## Update 2026-12-22 (Milestone C): Theme Engine

Theme Engine in `scarlix-core` (`theme_engine.rs`): token editor
metadata as the single source of truth, canonical deterministic token
serialization, and the ADR-004 two-stage universal theme export
(plan with per-token diff and SHA-256 hashes; apply re-validates,
refuses stale/altered plans, requires explicit overwrite approval,
atomic writes). Tauri commands
`theme_get_token_metadata/theme_validate/theme_plan_export/theme_apply_export`
and a Theme Studio UI (metadata-driven editor, backend validation,
labelled mock preview, export plan/diff/apply). This export is the
universal SUDP theme only; Noctalia target export remains Milestone D
and no Noctalia schema/paths/CLI were assumed. GUI launch and
bundling remain unverified.

## Update 2026-12-22 (Milestone D): Adapter SDK + Noctalia

Noctalia theme mechanism verified against the installed 5.8.0
package/binary and official docs before any mapper code was
written; evidence in `docs/adapters/noctalia-verification.md`.
Custom palette JSON (format version 2) in
`~/.config/noctalia/palettes/<Name>.json`, selected via `[theme]
source = "custom"` in `~/.config/noctalia/*.toml`; the golden
Midnight palette fixture is accepted by the installed binary
(`noctalia theme --theme-json`) and a config selecting it passes
`noctalia config validate`. Live-session behavior remains
unverified (no Noctalia session running; GUI not launched).

## Update 2026-12-22 (Milestone E): Widgets and Plugins

Noctalia plugin format verified before any scaffold code: installed
5.8.0 binary (`noctalia plugins lint` offline checker; a hand-written
minimal plugin.toml + Luau widget entry passed with 0 errors, and
lint notably does not enforce the supported plugin_api range) plus
official upstream docs (plugin.toml manifest, Luau entries, APIs
3..=63); evidence in `docs/adapters/noctalia-plugin-verification.md`.
Universal widget/plugin models, schemas and samples in core;
Noctalia scaffold export is inert text through plan/apply, never
executed/installed/enabled by Studio. Monaco editor is lazy-loaded
in Widget/Plugin Studio only. GUI launch and live Noctalia session
behavior remain unverified.

## Update 2026-12-22 (Milestone F): AI and Packages

AI Engine and Package Manager implemented in `scarlix-core`
(`ai.rs`, `package.rs`) with Tauri `ai_*`/`package_*` commands and
AI Assistant / Package Library UI. New core dependencies: `ureq` 2
(blocking, rustls) for the OpenAI-compatible provider and
`tar` + `flate2` for deterministic `.tar.gz` packages. AI tests run
only against a mock provider and a loopback mock HTTP server; no
real local or cloud AI endpoint has been contacted, and no API key
exists in the repository, project files or logs (keys are read from
a named environment variable at request time only). Package
signature metadata is reported as unverified. GUI launch, live
Noctalia session behavior and bundling remain unverified.

## Update 2026-12-22 (evening): GUI verified in the owner's niri session

The owner ran the debug binary himself in his own account/session on
hugox and reported the copied UI text back. Verified: ScarLiX Studio
0.1.0 on linux/x86_64 under Wayland with desktop niri; Noctalia
5.8.0 detected as the tested version (including `noctalia --version`
output); the Midnight sample shown as a valid SUDP project with its
palette; Adapter Manager capabilities/compatibility notes, AI
Assistant, Package Library and Widget & Plugin Studio sections all
rendered. This closes the "GUI never launched" gap. Still unverified:
live Noctalia behavior after selecting an exported palette (hot
reload and actual appearance), enabling a generated plugin in a live
session, any real AI endpoint, and release bundling.

## Update 2026-12-23 (Milestone G): plugin API versioning + transactional apply

Implemented after the owner's analysis of 74 desktop-customization
projects. Plugin API facts re-verified the same day: installed
`noctalia v5.8.0` on hugox; upstream manifest docs state supported
plugin APIs 3 through 63 and the 5.8.0 release notes say "Plugin API
version 63"; `plugin_api` is the oldest level required (cumulative).
Scaffold default remains 3 (base-level capabilities only), now
explicitly targetable and range-validated by Studio; generated
scaffold lint-checked offline with the real binary at plugin_api 3
and 42 (0 errors, 0 warnings; code never executed). Transactional
apply (ADR-006) wraps theme/adapter exports and package
install/uninstall with backup, rollback, undo, managed-path
manifest and doctor. Verification on hugox: cargo test --workspace
94/94 (was 80/80), clippy/fmt, npm test, svelte-check, frontend
build and debug binary — see CHANGELOG. Still unverified: GUI of
the new Undo/Doctor/plugin_api UI, live Noctalia palette/plugin
behavior, real AI endpoint, release bundling.

## Update 2026-12-23 (Milestone H): adapter 2.0, schema SDK, GUI redesign

Implemented and verified on hugox (no GitHub writes — the owner
decided uploads wait until Milestone M; no sudo; GUI not launched
into any session): H1 Noctalia version assessment against the
declared support range (exactly the tested 5.8.0, warning for
untested versions, plugin-API range claimed only for 5.8.0);
H2 schema-driven adapter options in the SDK (`options.rs`) with a
generated form (search, changed-only, diff, try-before-save) and
backend validation, Noctalia + example adapter schemas, options
recorded in the export manifest; H3 provenance headers/include
wrappers and rendered-config validation before plan/apply;
H4 plugin release checklist (version sync plugin.toml/catalog.toml,
thumbnail/README/translations, dependencies, review rules) in
Plugin Studio. GUI redesign: shell themes itself from the active
project tokens, topbar + section rail, rounded panels, one accent,
large controls, split Midnight-reference vs draft preview.
Verification: cargo test --workspace 112/112 (was 94/94), clippy,
fmt, npm test 9/9, svelte-check, frontend build, Tauri debug build,
binary copied to /tmp/scarlix-studio. Unverified: the redesigned
GUI visually (owner test pending), live Noctalia palette/plugin,
real AI endpoint, release bundle, licence.

## Update 2026-12-25 (Milestones N/O): Shell/Rice Studio

Implemented and verified on hugox (no GitHub writes, no sudo, GUI
not launched into any session): universal rice model with
shell/compositor/theme/apps layers and draft editor (live plate,
chapters, drag-and-drop bar lanes and desktop/lock widgets),
Noctalia layout rendering from keys verified against the
installed 5.8.0 binary (`config export full`) and official
desktop-widget docs; the generated sample config passed
`noctalia config validate` offline for all four bar positions.
Export is transactional plan/apply into a user-chosen directory;
live installation stays manual. Verification: cargo test
--workspace 229/229 (was 218/218), clippy/fmt clean, npm test
17/17, svelte-check 0/0, frontend build, Tauri debug build,
binary copied to /tmp/scarlix-studio. Unverified: new GUI section
visually (owner test pending), live Noctalia rendering/hot reload
and state settings.toml interaction, release bundle, licence.

## Update 2026-12-25 (Milestone P): compositor layer

Implemented and verified on hugox (no GitHub writes, no sudo, GUI
not launched into any session, no messages to a running
compositor): rice keybinds/window rules/layout in the universal
model, new scarlix-adapter-niri crate rendering a KDL include
file verified against installed niri 26.04 (default config,
`niri msg action --help`, official wiki, offline `niri validate
-c` probe experiments: full generated-shape file, off-variants
and the golden file valid; bogus action rejected; missing
optional include is a warning). Hyprland not installed there and
its conf-vs-Lua transition unverified, so the capability matrix
keeps it `unknown` and nothing is generated for it.
Verification: cargo test --workspace 241/241 (was 229/229),
clippy/fmt clean, npm test 19/19, svelte-check 0/0, frontend
build, Tauri debug build, binary copied to /tmp/scarlix-studio.
Unverified: Compositor chapter visually (owner test pending),
live niri include behavior, Hyprland, blur, release bundle,
licence.

## Update 2026-12-25 (Milestone Q): preset, gallery, dotfiles

Implemented and verified on hugox (no GitHub writes, no sudo, GUI
not launched into any session, nothing downloaded, no external
assets): deterministic preset packages with allowlist validation
(only five payload files, no command keys/secrets/URLs/absolute
paths/permissions, license audit, trust never above
local-unverified), strictly local gallery with wallpaper preview
(read locally in the UI), Try-as-draft vs validated transactional
Install, and dotfiles export with per-file diff, `.new` conflicts,
transactional apply and explicit local-only `git init` (never
commit/push). Package payload collection now includes the
referenced rice file.
Verification: cargo test --workspace 248/248 (was 241/241),
clippy/fmt clean, npm test 21/21, svelte-check 0/0, frontend
build, example rice validation, Tauri debug build, binary copied
to /tmp/scarlix-studio.
Unverified: Preset & Gallery chapter visually (owner test
pending), live Noctalia/niri behavior of exported files, release
bundle, licence.

## Update 2026-12-25 (Milestone R): more targets, own shell, import

Implemented and verified on hugox (no GitHub writes, no sudo, GUI
not launched into any session, no shell started): Caelestia rice
export (verified example-config entry/status ids; installed
caelestia-shell 2.6.0 present but not run, no version claimed),
new Waybar adapter (verified 0.16.0 package/man/default config;
omitted kinds warned, never custom modules), new Quickshell
own-shell generator (Studio QML templates; generated shell.qml
passes qmllint offline against noctalia-qs 0.0.12 after fixing
duplicate pill ids qmllint caught; live session unverified), DMS
still unknown/refused (not installed, schema unverified), dotfiles
rice import (declarative rebuild, QML/DMS reported unknown),
Targets & Import GUI chapter with honest target matrix, GPUI
recorded as future native runtime candidate only.
Verification: cargo test --workspace 261/261 (was 248/248),
clippy/fmt clean, npm test 21/21, svelte-check 0/0, frontend
build, Tauri debug build, binary copied to /tmp/scarlix-studio.
Unverified: Targets & Import chapter visually (owner test
pending), live Caelestia/Waybar/Quickshell rendering, DMS schema,
release bundle, licence.
