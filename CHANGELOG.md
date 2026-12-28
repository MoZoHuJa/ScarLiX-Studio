# Changelog

All notable changes to ScarLiX Studio will be documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/),
and the project adheres to semantic versioning.

## [Unreleased]

### Companion deck and advanced effects (Milestone Z, 2026-12-28)

- New **Companion** section and core `companion.rs`: phone/
  tablet touch deck pages by context (normal/idle/gaming/
  agent/meeting/lock, lock always wins and is display-only),
  tiles with registered action ids and typed state bindings,
  audio-reactive widgets (bars/ring/glow/wave, output or
  microphone level with separate opt-ins), elastic drag
  physics (bounded stretch, spring release) and Lottie motion
  widgets referenced by plain asset name.
- Honest boundary: design and export only. Studio runs no
  LAN server and opens no listener; pairing and transport
  belong to the companion runtime (Z1 Dekko/PhoneBox path or
  a future approved Z2). Commands and tokens never leave
  the PC; Lottie assets are user-supplied and never embedded
  or fetched.
- Power contract mirrors the shader wallpaper: fps cap
  (<= 60), mandatory sleep-after-idle, exactly 0 fps while
  sleeping, static (reduced motion), locked or gaming.
- Rice gained the optional `companion` layer (older rices
  round-trip unchanged); deterministic export of
  `scarlix.companion-deck` and `scarlix.effects` JSON plus a
  README naming every boundary. Details in
  `docs/rice/companion-deck.md`. Live phone/tablet behaviour
  and the GUI verdict remain hardware gates.

### Spatial desktop runtime (Milestone Y, 2026-12-28)

- New **Spatial** section and core `spatial.rs`: zoomable
  overview/launcher overlay (canvas/grid/cube-visual layouts,
  semantic zoom cards -> titles -> live values, search, window
  cap), per-workspace ambience and topic spaces (accent, tint,
  colour temperature, plain app names only), pins to canvas or
  screen, and a shader wallpaper that reacts (pointer/time/
  audio opt-in) and then sleeps.
- Honest boundary: the overview zooms cards, not live windows;
  live-window zoom remains the driftwm canvas-compositor target.
  Cube is a visual metaphor only, never a fork binding.
- Power contract: an animated shader must declare an fps cap
  (<= 60) and a sleep-after-idle budget; validation rejects an
  always-animating wallpaper. Effective fps is exactly 0 while
  sleeping, static (reduced motion), locked or in gaming mode.
- Rice gained the optional `spatial` layer (older rices
  round-trip unchanged); deterministic export of a Quickshell
  overview overlay, `scarlix.spatial` JSON, fragment shader and
  README naming every degradation. Details in
  `docs/rice/spatial.md`. Live Vega 11 behaviour and the GUI
  verdict remain hardware gates.

### Kiosk / companion deck editor (Milestone Z1, 2026-12-28)

- New **Kiosk Deck** section and core `kiosk.rs`: device
  profiles on the canvas plate (phone portrait/landscape,
  tablet split, browser panel; safe area, touch target, OLED
  pixel shift), pages as kiosk modes (shortcuts/controls/
  standby/music/tasks/agents/custom) with spatial neighbours,
  time rules (lock/idle -> standby -> dark), typed push values
  from the widget SDK, and a theme derived from the rice.
- Actions are **registered ids only** in the portable rice
  layer — no commands, URLs, paths or keys, so a shared rice
  is redacted by construction. Local payloads reach the
  Dekko/PhoneBox export solely for explicitly confirmed
  action ids; unconfirmed payloads are excluded and reported.
  Destructive actions require a confirmation gesture;
  sensitive pages are opt-in and never show on a locked PC.
- Deterministic export to the verified Dekko config format
  (`shortcuts.grid/dock/more`, theme object, `standby.*`,
  `tablet.beside`; PhoneBox pinned 0.13) plus a per-page
  privacy manifest. Studio opens no server and no LAN
  listener; pairing and revocation belong to PhoneBox.
  niri is untested upstream; live verification with a real
  phone is the closing gate.

### New targets: driftwm, Mandara, toast, matrix (Milestone X, 2026-12-28)

- New **Targets** section: capability/degradation matrix for
  every export target (core `targets.rs`, commands
  `targets_matrix` / `targets_degradation`). Editor zoom is
  not desktop zoom — only driftwm (canvas compositor) zooms
  live windows; every non-supported cell names how the
  feature degrades, unknown formats generate nothing.
- **driftwm adapter** (partial): canvas compositor config
  from the verified documented format only (canvas/zoom/
  snap/decorations, verified keybind actions, exact-matcher
  window rules, plain-name autostart; shell syntax refused).
  GPL-3.0 upstream: format only, no code. No version tested;
  live test in a separate session only.
- **Mandara adapter** (partial): TOML merge fragment
  (`[bars]`, `[style]`, `[typography]`, desktop widgets)
  from the verified documented format only. Theme seed
  serialization is undocumented and never guessed, so exact
  colours stay in the rice. GPL-3.0 upstream: format only.
- **niri minimize-to-toast** (opt-in): niri has no native
  minimize, so the niri export also carries a toast KDL
  fragment + python3 helper toggling the focused window
  into a small floating card and back (mechanism inspired
  by Noctaliafloating, MIT; own implementation). Nothing is
  enabled until the user installs the script and adds the
  include line. Details in `docs/rice/targets.md`. Live
  driftwm/Mandara/toast behaviour remains owner-verified.

### Widget SDK contracts and service catalog (Milestone W, 2026-12-28)

- New **Widget SDK** section: service-widget catalog (weather,
  system, Docker first), contract JSON with hard validation,
  capability/permission chips, layout playground, lifecycle
  simulator, backend service-data fetch and credential-reference
  status.
- Core `widget_sdk.rs`: declared capabilities/permissions above the
  WASM sandbox with exact least-privilege matching (unknown or
  unjustified declarations, always-on lifecycle, frontend service
  data and API-key values in a contract are hard rejections),
  schema `schemas/widget-sdk/contract-1.0.0.json`, lifecycle state
  machine that runs only while the widget is in use, layout as a
  pure WASM function (no data imports, determinism checked, fuel
  capped), Docker containers read read-only via the local unix
  socket, and API keys kept behind the local backend (credential
  reference + presence only, never sent to the frontend). Details
  in `docs/rice/widget-sdk.md`. Live GUI, real Docker daemon and
  real API-key fetch remain unverified.

### Morph surfaces, Scenes and blueprints (Milestones U+V, 2026-12-28)

- New **Morph & Blueprint** section: island / bar-card /
  bento-hub surfaces with collapsed and expanded states,
  animated preview with scrub slider, widgets synchronized
  across surfaces (a sync group must show the same widget),
  Scenes/Looks captured and applied in one click, and a glass
  toggle that restores the exact previous material.
- Rice model gained an optional `morph` layer (core `morph.rs`,
  schema `$defs/morph`); older rices round-trip unchanged.
- Wallpaper blueprints (core `blueprint.rs`): deterministic
  OKLab palette extraction from samples with locked colours kept
  exact, shareable pure-data blueprint package with credits and
  per-resolution variants (URLs/paths/scripts rejected),
  isolated preview diff, and apply that preserves user
  overrides. Details in `docs/rice/morph-blueprint.md`.

### Canvas editor and glass material (Milestones S+T, 2026-12-28)

- New **Canvas & Glass** section: zoomable simulated desktop
  (zoom to cursor, pan, fit/100 %/zoom-to-selection), drag and
  resize of bars/windows/widgets/islands/docks with snap guides,
  lock/duplicate/remove, undo/redo, semantic zoom, minimap,
  free and bento layout. Draft stays in the browser profile;
  the live desktop is never touched from the editor.
- Glass material tokens (opacity, blur, tint, rim, noise, glow,
  radius) with milky/dark/Light Table presets, WCAG readability
  check over light and dark wallpapers, honest blur degradation
  for targets without compositor blur.
- Motion tokens with spring presets, reduced-motion support and
  a gaming fallback that disables blur and animation together.
- Rice model gained optional `canvas` and `material` layers
  (core `canvas.rs`/`material.rs`, schema updated); older rices
  round-trip unchanged. Editor zoom is not desktop zoom — live
  window zoom needs a canvas compositor (Milestone X).
  Details in `docs/rice/canvas-glass.md`.

### Fixed

- AI health check without a selected model no longer fails with
  "model must not be empty" (the `ai_health` example panicked on
  it). Health checks validate via
  `AiProviderConfig::validate_for_health_check` /
  `OpenAiCompatibleProvider::for_health_check`, so the built-in
  endpoint profiles (which ship with no model) can list what an
  endpoint offers; generation still requires a model and refuses
  with a structured `AI_CONFIG_INVALID` error.

### Nix flake and AUR package (point 2, 2026-12-27)

- `flake.nix` pinned to nixpkgs `nixos-26.11`: dev shell
  (`nix develop`, GTK 3 + WebKitGTK 4.1 stack, cargo/rustc,
  cargo-tauri, Node.js) and `packages.default` built with
  `rustPlatform.buildRustPackage` + `cargo-tauri.hook`, crates
  from `Cargo.lock`, npm deps via `importNpmLock`. Nix is not
  installed on the development machine, so the flake is
  statically checked only — `nix flake check`/`nix build` not yet
  run, no `flake.lock` yet (first run: `nix flake lock`).
- AUR package prepared in `packaging/aur/` as
  `scarlix-studio-bin` (prebuilt release tarball; plain name left
  for a future source build) with `PKGBUILD` + `.SRCINFO`,
  verified locally with `makepkg`. Not published: the source URL
  resolves only after the v0.2.0 GitHub release is published, and
  AUR publishing (account, SSH key, push) is an owner step.
  Details EN/SK in `docs/packaging/README.md`.

## [0.2.0] - 2026-12-27

First packaged release (point 1): version 0.2.0 across the
workspace, final app icon (rounded Midnight tile, geometric S,
generated deterministically by `scripts/generate-icons.py`),
`scripts/build-release.sh` producing the Linux x86_64 tarball
(user-local `install.sh`, desktop entry, icons) and AppImage via
the Tauri bundler, plus `SHA256SUMS` and `release-manifest.json`.
No publisher signing key is bundled, so artifacts are checksum-
verified, not cryptographically signed. Release notes EN/SK in
`docs/release/notes-0.2.0.md`; publishing steps in
`docs/release/README.md` (the GitHub connector has no
tag/release creation tool, so publishing stays a manual owner
step with a prefilled form link).


### Ready-made ScarLiX templates (2026-12-27)

- Three complete featured environments designed for Morena's work,
  shown first with plate previews when creating a Shell / Rice
  draft and as the first built-in presets: **ScarLiX Dev**
  (niri + Noctalia, Violet Night, live CPU/RAM, editor/browser
  binds and workspaces), **ScarLiX Gaming** (Hyprland + Noctalia,
  Ember Dusk, minimal bottom bar, no blur/animations, gaming
  intent, Steam bind/workspace) and **ScarLiX Family / Focus**
  (niri + Noctalia, Forest Mist, large readable bar, welcome and
  calendar widgets, opt-in weather label).
- Featured creation uses the template palette deterministically;
  one-click GUI creation and `preset <id> -o <dir>` share the same
  preview metadata. Draft/preset writes remain data-only and
  transactional. EN/SK texts, docs in `docs/rice/templates.md`.

### Diagnostics CLI, preset, live preview, WASM sandbox (2026-12-27)

- Diagnostic CLI in the same binary (Starship-inspired):
  `doctor` (environment, adapters, managed-path health),
  `timings` (core operation µs), `explain`, `print-config`,
  `commands --json` catalogue for scripts/AI agents. GUI
  Diagnostics & Tools section mirrors it. EN/SK texts.
- Built-in presets, one command: `preset --list`,
  `preset <id> -o <dir> [--force]` and a GUI one-click section.
  Transactional write with backup/undo; overwrite refused
  without explicit approval.
- Live preview channel: draft theme/rice publishes atomically
  to `$XDG_STATE_HOME/scarlix-studio/preview/preview.json` with
  revision counter; revert restores the previous payload.
  Shell-side watching is live-session work (point 3).
- WASM plugin sandbox (wasmi 2.x, MIT/Apache-2.0): fuel and
  memory/table/instance limits, no filesystem/network/WASI
  imports, metrics host function only with the declared
  `system.metrics.read` permission, built-in test plugin.
  Manifest runtime kind `wasm` with `.wasm` entrypoint.
- Docs: `docs/diagnostics-cli.md`. Mandara (GPL-3.0) was
  inspiration only; no code or assets taken.

### Hardware verification runbook (2026-12-27, point 3 preparation)

- `docs/verification/hw-runbook.md`: step-by-step live-session
  verification for the owner (Noctalia palette/plugin, desktop
  modes, Display Deck, own Quickshell shell, GPUI bar, Hyprland
  Lua module, COSMIC import, registry, AI endpoint/keyring),
  each with expected result and rollback. Offline checks on
  hugox re-run without a session: palette theme check, plugin
  lint, Hyprland `--verify-config`, qmllint, GPUI self-test,
  cargo 304/304, npm 38/38. Live steps remain owner-verified.

### Live bar widget data (2026-12-26, point 12)

- Generated Quickshell shell pills now show live values instead
  of labels where a verified source exists: clock/date (ticking),
  battery via UPower (hidden without a battery, `+` charging),
  network via Quickshell Networking (connected device/SSID),
  volume via Pipewire default sink, CPU/RAM via `/proc/stat` +
  `/proc/meminfo` FileView readers. Imports/code are emitted
  only for kinds in the rice; brightness/temperature/bluetooth
  stay labels — no faked data.
- Weather is strictly opt-in: a weather bar item needs explicit
  latitude/longitude + `open-meteo` source settings (edited in
  Rice Studio). Only then does the generated shell contain a
  visible Open-Meteo `XMLHttpRequest` (30 min refresh, export
  plan warns); otherwise it is a label and the shell contains no
  network code at all. Studio fetches only on an explicit click.
- Rice Studio plate preview shows live values from this machine
  (battery/network/CPU/RAM/clock, polled every 2 s from
  `/proc` + `/sys`); GPUI prototype bar gained the same live
  chips with mirrored parsers. Core parsers in
  `scarlix-core::live_data` with fixture tests; EN/SK texts.
  See `docs/rice/live-widgets.md`.

### Registry / marketplace (2026-12-26, point 9)

- Static preset/plugin registry: `scarlix.registry` 1.0.0 index
  (`index.json`, schema in `schemas/registry/`) with kind, channel
  (stable/beta/rolling), license, declared trust and a pinned
  artifact SHA-256 + size per entry. Sources are user-added local
  directories/index files (offline) or HTTPS index URLs (plain
  HTTP loopback only, for local test servers), persisted in a
  sources JSON file; nothing is fetched automatically and remote
  fetch/download need explicit network approval.
- Index and entry HMAC-SHA256 signatures reuse the Milestone K3
  shared-key model (key from a named environment variable, never
  stored); failed verification blocks install, a source may
  require verified signatures, and unsigned/no-key/Ed25519 states
  are reported unverified. Artifact hash/size mismatch is a hard
  refusal before anything is written.
- Install is plan/apply over the existing transactional package
  install, with manifest cross-check and declared-trust
  revalidation against the payload; Studio never enables a plugin
  or executes artifact code. New Registry GUI section (EN/SK).
  Verified offline with fixtures and a loopback HTTP test server;
  no public registry exists yet. See `docs/registry/README.md`.

### GPUI prototype (2026-12-26, point 8)

- Standalone native-Rust shell/widget prototype in
  `prototypes/gpui-shell/`, outside the workspace build: GPUI 0.3.0
  (Apache-2.0, pinned) layer-shell top bar with workspace indicators,
  live clock and demo buttons, themed from the Midnight tokens.
  Studio GUI stays Tauri + Svelte; this is not a migration.
- GPUI 0.3.0 does expose Wayland layer-shell
  (`WindowKind::LayerShell`), removing the blocker assumed earlier.
  Measured on hugox: 28 MB stripped binary, 587-crate tree, 6m01s
  first build, 5/5 logic tests. Live session behaviour unverified.
  Verdict and recommendation: `docs/gpui-prototype.md`.

### Card text overflow fix (2026-12-26, hugox maximized window)

- Long lines inside cards (Shell / Rice Studio, desktop modes)
  overflowed and were cut off mid-word at the card edge: bare
  `1fr` grid tracks cannot shrink below their content, so long
  paths, argv and JSON in `code`/`pre` stretched the card and
  the layout's `overflow-x: hidden` clipped it. All grid tracks
  are now `minmax(0, 1fr)` (auto-fill floors capped at 100%),
  grid/flex children may shrink (`min-width: 0`), and long
  tokens wrap (`overflow-wrap: anywhere` on `code`/`pre`).
- Main layout uses the full window width up to 96rem instead of
  82rem, so a maximized 1600px window no longer leaves wide
  empty strips beside the navigation and the scrollbar.

### Scrollbar second fix (2026-12-26, hugox TailRemote re-check)

- The styled native scrollbar from the previous fix was still
  invisible in the running app: WebKitGTK ignores
  `::-webkit-scrollbar` styling and renders a thin auto-hiding
  GTK overlay scrollbar, and `scrollbar-width: thin` made it
  thinner still. The native scrollbar is now hidden and the app
  draws its own always-visible scrollbar rail (track + thumb,
  draggable, click-to-jump) whenever the main content overflows.
- Bottom padding moved from the scroll container to `.content`
  (WebKit drops scroll-container bottom padding on overflow, so
  the last section looked cut off); `100vh` fallbacks added
  before `100dvh` heights.
- Environment grid is a deterministic 3+3 tile layout (2+2+2,
  then 1 column when narrow) instead of auto-fit's ragged 4+2.

### GUI readability fixes (2026-12-26, hugox TailRemote review)

- Main content now scrolls inside the app shell with an always
  visible styled scrollbar; nothing is cut off at 1600x900 or in
  smaller windows.
- Environment card is a responsive grid of data tiles instead of
  one narrow column with dead space beside it.
- Base font size 17px, secondary text lifted toward the main
  text colour (WCAG AA), no UI font below 0.9rem; subtitle and
  field labels larger and higher contrast.

### DMS and COSMIC formats (2026-12-25, point 7)

- DMS (renamed Dux Shell in v2.0): the officially documented
  surface is now generated — custom theme JSON (17 required
  colors) plus a sparse `config.d/50-scarlix-studio.json`
  drop-in (theme activation, font family, no `configVersion`).
  The full `settings.json` schema stays internal
  (configVersion 54, no official schema), so `barConfigs` is
  never generated from scratch. Status: partial, no version
  tested on hugox.
- New `scarlix-adapter-cosmic` crate: rice theme tokens render
  to one importable ThemeBuilder `.ron` file (palette, tints,
  accent, corner radii, gaps, frosted), verified from
  libcosmic/cosmic-settings 1.12.0 sources. Panel/shortcuts
  not generated; import via COSMIC Settings, live config
  never written.
- Targets chapter lists DMS and COSMIC as partial; capability
  matrices updated. Evidence:
  `docs/adapters/dms-verification.md`,
  `docs/adapters/cosmic-verification.md`.

### Hyprland Lua generator (2026-12-25, point 6)

- New `scarlix-adapter-hyprland` crate: the rice compositor layer
  renders to one Studio-owned Lua module
  (`hyprland/scarlix-studio.lua`) for Hyprland >= 0.57, installed
  with a single `pcall(require, "scarlix-studio")` line. Legacy
  hyprlang `.conf` is never generated. niri stays primary;
  Hyprland is the second session / gaming target.
- Generated: general/decoration/blur, animation curves/leaves,
  dwindle/master/scrolling/monocle layout + parameters, window
  and workspace rules, keybinds from an allowlisted dispatcher
  table (unsupported actions omitted with a warning), autostart
  application names only, opt-in gaming preset
  (allow_tearing + game-content rule). Every string is escaped;
  command lines are not representable in a rice.
- Rice model gained `layout`, `animations`, `autostartApps` and
  `gaming` compositor fields (schema + validation, backwards
  compatible). Capability matrix now pins Hyprland 0.57.2 cells;
  Targets chapter and dotfiles export cover the new target;
  EN/SK UI texts added.
- Verified offline on hugox against installed Hyprland 0.57.2:
  `luac -p` and `Hyprland --verify-config` pass on the generated
  module (negative control with a bogus key fails). Live session
  behaviour remains owner-verified only.

### JPEG/WebP wallpaper decoding (2026-12-25, point 5)

- Wallpaper palette extraction now decodes JPEG (`zune-jpeg`,
  MIT OR Apache-2.0 OR Zlib) and WebP (`image-webp`, MIT OR
  Apache-2.0; lossy, lossless, first frame of animated) in
  addition to PNG/PPM/BMP. Both decoders are pure Rust.
- Dimensions are checked from headers before the full decode
  allocation; the existing 64 MiB file and 100M pixel caps
  apply, WebP gets a decoder memory limit, and corrupt or
  truncated files are refused as `PALETTE_IMAGE_INVALID`.
- Tests use generated 16x16 samples (JPEG, WebP lossless and
  lossy) plus truncation cases. Interlaced PNG remains refused.

### AI endpoint profiles and credential store (2026-12-25, point 4)

- OS credential store (Linux Secret Service via `secret-tool`) is
  now the primary API-key source, the named environment variable
  the fallback. Keys travel over stdin only, are never returned to
  the UI or logged; the UI can set, delete and check existence.
- Built-in endpoint profiles: llama.cpp, Ollama and LM Studio
  (local), a home server on the LAN, and cloud opt-in (HTTPS,
  consent per request). Health check lists models from
  `GET /models` with latency; the model field offers them.
- Verified against a local mock OpenAI-compatible server on
  hugox (health check + model list). No real model server was
  running on hugox, so behaviour against a real model remains
  unverified; the muse-dev account has no login keyring
  collection, so the Secret Service round-trip is unverified
  there and needs a desktop session.

### GUI localization EN/SK (2026-12-25, point 11)

- The whole Studio GUI is now localized in English and Slovak:
  859 message keys covering navigation, every section/chapter
  heading, buttons, form labels, statuses, notices and the
  explanatory text of all sections, including Shell / Rice
  Studio with its chapters and widget catalogs.
- Language switcher (EN/SK) in the top bar; the choice persists
  in localStorage and the first start follows the system
  language (Slovak systems start in Slovak). Switching
  re-renders immediately, no restart.
- `src/lib/i18n.js` (+ `.d.ts`) implements catalogs, fallback to
  English, `{name}` interpolation, system-language detection and
  persistence as a Svelte-contract store, unit-tested in
  `tests/i18n.test.mjs` (key completeness SK vs EN, placeholder
  parity, fallback, detection, persistence).
- Backend error codes/messages and backend-sent data (adapter
  manifests, token metadata, findings, warnings, status/action
  codes) deliberately stay as sent; see `docs/i18n.md` for the
  exact boundary.

### Technical debt (2026-12-25, point 10)

- All 115 Tauri commands are now async wrappers running their
  synchronous bodies via `spawn_blocking` (audit S11), so
  filesystem, network and other long operations no longer block
  the UI thread. Command signatures and behavior are unchanged.
- Major dependency updates: `ureq` 2.12.1 → 3.6.0 (no redirects,
  HTTP status handled with the same bounded error excerpt),
  Vite 7.3.8 → 8.4.6 with `@sveltejs/vite-plugin-svelte` 6.2.4 →
  7.4.0, Monaco 0.52.2 → 0.58.0 (new export paths; `dompurify`
  overridden to ^3.5.2 for GHSA fixes), TypeScript 5.9.3 → 7.1.2
  (svelte-check experimental TS7 support via
  `@sveltejs/ts-content-mapper`). Node >= 22.12 required.
- `cargo audit` added to CI (workflow file must reach GitHub via
  the web editor; the snapshot route cannot upload workflows).

### Security / audit fixes (2026-12-25)

- Full code audit worked through (3 critical, 14 high, 19 medium,
  11 low): apply paths revalidate instead of trusting frontend
  plans, transaction undo targets the latest committed transaction,
  AI consent is bound to the previewed request hash, shell/mode
  process identity is PID + start time + executable (PID 0/1 never
  signalled), git sources run isolated with origin checks, import
  refuses symlinked parents and live-config destinations, frontend
  style interpolation is validated (`cssSafe`), and changing a plan
  input clears its approval. Detail and known limits:
  `docs/audit-2026-12-25.md`.
- **Breaking:** HMAC package signatures made before this change no
  longer verify (signer/algorithm are now authenticated; unknown
  manifest fields are preserved and signed). Re-sign packages.
- Secret environment variable names must contain `KEY`, `TOKEN` or
  `SECRET`; legacy shell state without process identity is treated
  as unverified and is not signalled; unknown/config/extensionless
  component files now count as code for trust purposes.
- Dependencies: `cargo update` + `npm update` within semver,
  `sha2` 0.11, MSRV corrected to Rust 1.92, Vite floor `^7.3.8`,
  CI actions `@v7` prepared locally (workflow upload needs the
  GitHub web editor). Deferred: ureq 3, Vite 8, Monaco 0.58,
  TypeScript 7. `npm audit` clean; `cargo audit` unavailable on the
  dev machine, not run.
- README: per-distribution installation guides (Arch, CachyOS,
  Debian/Ubuntu, Fedora, openSUSE, NixOS) and a compatibility
  table; only CachyOS + niri + Noctalia 5.8.0 is verified, the rest
  is expected/unverified. No Nix flake is in the repository yet;
  the NixOS section is a proposed dev shell.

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

- MIT license (2026-12-25): the owner chose MIT. `LICENSE` added
  (Copyright (c) 2026 Morena / ScarLiX Studio), Cargo workspace and
  `package.json` declare `MIT`, built-in adapter manifests declare
  `MIT`, and docs that called the license undecided now state MIT.
  Copyleft upstreams (Caelestia GPL-3.0, Quickshell LGPL-3.0) remain
  format/external-runtime targets only; no upstream code or assets
  are shipped.
- Milestone R (2026-12-25): more rice targets, own shell, import.
  Caelestia rice export (sparse `shell.json`: verified
  `bar.entries`/`bar.statusIcons` ids, lanes joined by spacers,
  appearance scales; colors dynamic upstream, no version claimed
  as tested — installed 2.6.0 not run in a session). New
  `scarlix-adapter-waybar` crate: `config.jsonc` + `style.css`
  from verified Waybar 0.16.0 module names; kinds without a module
  omitted with a warning, never `custom/*`; bar only. New
  `scarlix-adapter-quickshell` crate: Studio-owned generated
  `shell.qml` (bar pills, launcher over desktop entries,
  notification popups) + README; Quickshell LGPL-3.0 stays an
  external runtime, templates lint-verified offline against
  noctalia-qs 0.0.12, live session owner-verified only. DMS stays
  `unknown`: settings schema unverified, export refused with the
  limit named. Capability matrix and Rice Studio Targets & Import
  chapter cover all targets with honest status; export dispatch,
  diff-before-Apply and transactional apply for every target.
  Dotfiles rice import rebuilds declarative parts (Studio rice,
  Waybar config/colors, Caelestia shell.json, niri layout values)
  read-only into a draft; programmable QML and DMS settings are
  reported unknown, never executed. GPUI recorded in docs as a
  future native runtime prototype candidate (no migration, no
  implementation).
- Milestone Q (2026-12-25): preset package, allowlist validator,
  gallery and dotfiles export. A rice preset is a deterministic
  package (existing tar.gz format, I2 sanitization, optional K3
  HMAC signature) with exactly five payload files (SUDP manifest,
  `preset/preset.json` metadata with author/version/license/
  dependencies/computed isDark+dominant color, rice model, theme
  tokens, generated README; schema `schemas/preset/preset-1.0.0.json`).
  The allowlist validator refuses non-allowlisted files/keys,
  command/script/exec keys, secrets, URLs, absolute paths and
  declared permissions, audits the license (permissive/copyleft
  named, unknown warned, missing refused) and keeps trust at
  `local-unverified` for packages. Package payload collection now
  includes the referenced rice file. Rice Studio gained a Preset &
  Gallery chapter: preset export form, strictly local gallery scan
  with CozyTile cards previewed on the user's own wallpaper (read
  locally, never uploaded), query/hue/darkness/valid filters,
  Try-as-draft vs validated transactional Install, and dotfiles
  export (rice/tokens/preset/Noctalia TOML/niri KDL/README with
  include lines, per-file diff, `.new` conflicts unless overwrite
  is approved, transactional apply with undo/doctor, explicit
  local-only `git init`, never commit/push). Nothing is downloaded
  and no external assets are bundled.

- Milestone P (2026-12-25): compositor layer of the rice editor.
  Universal model extended with keybinds (chord + universal action,
  typed arguments, `launch-app` with a declared application name
  only — shell commands/argv/autostart are not representable),
  window rules (match app-id/title, floating/maximized/fullscreen,
  workspace, opacity, corner radius, clip) and layout parameters
  (focus-ring width, center-focused-column, default column
  proportion); schema and validation updated, duplicate enabled
  chords are conflicts, old rice files still parse. New
  `scarlix-adapter-niri` crate renders a Studio-owned KDL include
  file (`niri/scarlix-rice.kdl`, one manual include line, the
  user's config is never edited) from constructs verified against
  installed niri 26.04 (default config, `msg action --help`,
  official wiki, offline `niri validate` experiments incl. the
  golden file; a bogus action fails validation). Capability
  matrix per feature: niri 26.04 supported, Hyprland/other
  unknown (not installed; conf-vs-Lua transition unverified), no
  Hyprland generation. Rice Studio gained a Compositor chapter
  (keybind table with conflict highlighting, window-rule form,
  layout sliders, matrix, include instructions); user keybinds
  survive theme/shell changes (L3). Export target `niri` joins
  noctalia/universal in the transactional plan/apply with
  diff/undo/doctor. cargo test --workspace 241/241 (was 229/229),
  clippy/fmt clean, npm test 19/19, svelte-check 0/0, frontend
  build and Tauri debug binary. Unverified: the Compositor
  chapter in the owner's session, live niri behavior of the
  include file (duplicate chords vs the user's own binds, live
  reload), Hyprland, blur rendering, release bundle, licence.

- Milestones N/O (2026-12-25): Shell/Rice Studio — rice editor
  for Noctalia/niri. N: universal rice model (`rice/rice.json`,
  schema `schemas/rice/rice-1.0.0.json`, SUDP project type `rice`
  with `content.rice`) with shell/compositor/theme/apps layers,
  validation rejecting command/script keys, absolute paths, URLs
  and secrets; three built-in templates; draft state separated
  from the live desktop with base-vs-draft diff and revert; new
  GUI section with a live plate preview (bar/desktop/lock),
  chapter editors and hover highlighting, themed from the rice
  tokens. O: drag-and-drop bar lanes (start/center/end) with
  position/form/thickness/margins/spacing/radius/opacity/capsule
  controls, desktop and lock widgets dragged on the plate or
  anchored on a 3x3 grid, and a Noctalia adapter rendering one
  declarative `noctalia/scarlix-rice.toml` plus palette from
  keys verified against the installed 5.8.0 binary
  (`config export full`) and official desktop-widget docs;
  unknown widget kinds/settings are refused as unknown. The
  generated config passed `noctalia config validate` offline for
  all four bar positions. Export is plan/apply into a
  user-chosen directory through the transactional apply
  (backup/rollback/undo/doctor); installation into
  `~/.config/noctalia/` stays manual and Studio never edits the
  user's own config. Compositor config generation remains
  Milestone P. cargo test --workspace 229/229 (was 218/218),
  clippy/fmt clean, npm test 17/17, svelte-check 0/0, frontend
  build and Tauri debug binary. Unverified: the new GUI section
  in the owner's session, live Noctalia rendering/hot reload of
  the generated file and interaction with state `settings.toml`
  overrides, release bundle, licence.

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
