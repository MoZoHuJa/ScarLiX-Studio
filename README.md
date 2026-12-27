# ScarLiX Studio

Open, extensible desktop customization and development platform for Linux
(Wayland). Design, develop, validate, preview, package and export desktop
customization projects — themes, widgets and plugins — without tying the
project model to one compositor or shell.

The GUI is localized in English and Slovak (top-bar EN/SK
switcher, persisted choice, Slovak systems start in Slovak);
see `docs/i18n.md`.

> Status: **Milestones A–R complete in code, plus the 2026-12-25 audit-fix pass** (Shell/Rice Studio rice editor for Noctalia/niri incl. compositor layer, preset packages with allowlist validation, local gallery, dotfiles export, Caelestia/Waybar/own-Quickshell targets, DMS/Dux Shell and COSMIC theme targets partial (point 7), a standalone GPUI 0.3.0 layer-shell shell prototype outside the workspace build (point 8, `prototypes/gpui-shell/`, verdict in `docs/gpui-prototype.md`), a static preset/plugin registry with pinned artifact hashes, channels and HMAC-signed index/entries (point 9, `docs/registry/README.md`; local or HTTPS sources the user adds, nothing fetched automatically), dotfiles rice import, and apply-path revalidation after a full code audit — see `docs/audit-2026-12-25.md`). SUDP 1.0 schemas, a sample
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
> JPEG/WebP wallpapers decode for palettes; interlaced PNG is
> refused with a named limit,
> dominant-color input is the fallback), six offline seed
> palettes and five named modes (Midnight, Daylight, Vivid,
> Velvet, Porcelain), split before/after preview with contrast
> checks, atomic dark/light specialisation of the whole token set
> (topbar quick switch; Studio restyles itself), declarative
> export formats (colors.json read/write of all 29 tokens,
> base16/Stylix scheme YAML, presets.json import; COSMIC theme
> export is partial via the rice target — ThemeBuilder .ron
> verified from COSMIC 1.12.0 sources), and Noctalia dark/light/both palette variants through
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
> adapter (verified runtime/IPC descriptor; point 7 adds the
> documented custom-theme + config.d drop-in export, full
> settings schema stays internal/unknown), the capability ×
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

## Installation

### Release packages (0.2.0)

Linux x86_64 artifacts are built by `scripts/build-release.sh`
into `dist-release/`: a tarball
(`scarlix-studio-0.2.0-linux-x86_64.tar.gz`, user-local
`install.sh`, no root) and an AppImage
(`ScarLiX_Studio-0.2.0-x86_64.AppImage`), with `SHA256SUMS` and
`release-manifest.json`. Verify downloads with
`sha256sum -c SHA256SUMS`. Artifacts are checksum-verified, not
cryptographically signed (no publisher key yet). Runtime needs
GTK 3 + WebKitGTK 4.1. Release notes EN/SK:
`docs/release/notes-0.2.0.md`; packaging and publishing:
`docs/release/README.md`. Building from source is below.

ScarLiX Studio is a Linux desktop app built with Tauri 2, Svelte 5 and
Rust. It uses the system WebKitGTK 4.1 webview (GTK 3), so on Linux it
needs the Tauri system dependencies for your distribution, plus:

- **Rust ≥ 1.92** (stable; the workspace `rust-version` — Tauri 2.13 requires it)
- **Node.js ≥ 22** with npm (`engines` in `package.json`)
- **git**

Tauri documents the system packages per distribution [1]; the lists
below follow them, with `git`, Node.js, an explicit GTK 3 development
package and `patchelf` (used by the AppImage bundler on Linux) added.
If your distribution's Node.js is older than 22, install the current
LTS from [nodejs.org](https://nodejs.org) instead, as Tauri recommends
[1], and check with `node -v`.

Rust can come from your distribution (`rust` + `cargo`, or `rustup`)
or from rustup, which Tauri documents as:

```sh
curl --proto '=https' --tlsv1.2 https://sh.rustup.rs -sSf | sh
```

### Arch Linux

```sh
sudo pacman -Syu
sudo pacman -S --needed \
  webkit2gtk-4.1 \
  base-devel \
  curl \
  wget \
  file \
  openssl \
  appmenu-gtk-module \
  libappindicator-gtk3 \
  librsvg \
  xdotool \
  gtk3 \
  git \
  nodejs \
  npm \
  patchelf \
  rustup
rustup default stable
```

The first block of packages is Tauri's Arch list verbatim [1].

#### AUR (Arch User Repository)

`packaging/aur/` contains a prepared AUR package,
**`scarlix-studio-bin`** — the prebuilt release tarball
repackaged for pacman (the `-bin` suffix leaves the plain
`scarlix-studio` name free for a future source build). It is
**not published to the AUR yet**, and its source URL only
resolves once the v0.2.0 GitHub release is published with the
tarball attached; until then it can be built locally with
`makepkg` next to a copy of the tarball. Publishing steps and
details: `docs/packaging/README.md`.

### CachyOS

CachyOS is Arch-based and uses `pacman` with the Arch repositories
[5], so the Arch commands above apply unchanged. This is the
development platform: ScarLiX Studio is built and run on CachyOS
(x86_64) with niri + Noctalia — **verified**.

### Debian / Ubuntu

```sh
sudo apt update
sudo apt install \
  libwebkit2gtk-4.1-dev \
  build-essential \
  curl \
  wget \
  file \
  libxdo-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  libgtk-3-dev \
  git \
  patchelf
```

This is Tauri's Debian list [1] plus `libgtk-3-dev`, `git` and
`patchelf`. Install Node.js ≥ 22 (LTS from nodejs.org if your release
ships an older one) and Rust via rustup (above). Ubuntu 22.04 / Debian
12 are the oldest baselines that provide `libwebkit2gtk-4.1-dev` from
their standard repositories [3]; older releases only ship the 4.0 API
and cannot build Tauri 2 apps — *expected from Tauri docs, unverified
for ScarLiX Studio*.

### Fedora

```sh
sudo dnf check-update
sudo dnf install \
  webkit2gtk4.1-devel \
  openssl-devel \
  curl \
  wget \
  file \
  libappindicator-gtk3-devel \
  librsvg2-devel \
  libxdo-devel \
  gtk3-devel \
  git \
  nodejs \
  npm \
  patchelf
sudo dnf group install "c-development"
```

Tauri's Fedora list [1] plus `gtk3-devel`, `git`, Node.js and
`patchelf`; Rust via rustup (above) or `sudo dnf install rust cargo`.
Check `node -v` reports ≥ 22. *Unverified for ScarLiX Studio.*

### openSUSE (Tumbleweed / Leap)

```sh
sudo zypper up
sudo zypper in \
  webkit2gtk3-devel \
  libopenssl-devel \
  curl \
  wget \
  file \
  libappindicator3-1 \
  librsvg-devel \
  gtk3-devel \
  git \
  nodejs \
  patchelf
sudo zypper in -t pattern devel_basis
```

Tauri's openSUSE list [1] plus `gtk3-devel`, `git`, Node.js and
`patchelf`. Note the package name: openSUSE's `webkit2gtk3-devel`
provides the WebKitGTK **4.1** API (the `3` refers to GTK 3), which is
what Tauri 2 needs [1]. The unversioned `nodejs` package resolves to
the current Node.js line and pulls in npm; verify `node -v` ≥ 22,
otherwise use the LTS from nodejs.org. Rust via rustup (above) or
`sudo zypper in rust cargo`. *Unverified for ScarLiX Studio.*

### NixOS / Nix

The repository ships a `flake.nix` pinned to the stable
`nixos-26.11` nixpkgs channel (Node.js 24 by default, Rust well
past 1.92):

```sh
git clone https://github.com/MoZoHuJa/ScarLiX-Studio.git
cd ScarLiX-Studio
nix flake lock   # first run only: create flake.lock, then commit it
nix develop      # dev shell: cargo/rustc, cargo-tauri, Node.js,
                 # GTK 3 + WebKitGTK 4.1 system libraries
nix build        # packages.default -> ./result/bin/scarlix-studio
nix run          # build and run (needs a Wayland session)
```

The package uses the nixpkgs-documented Tauri route
(`rustPlatform.buildRustPackage` + `cargo-tauri.hook` [2][6]);
crates come from the committed `Cargo.lock` and npm packages from
`package-lock.json` (`importNpmLock`), so there are no
hand-maintained dependency hashes. The dev shell exports
`XDG_DATA_DIRS="$GSETTINGS_SCHEMAS_PATH"`, needed on Wayland for
the correct display scale [2]. Details: `docs/packaging/README.md`.

*Verification status: Nix is not installed on the development
machine, so the flake is statically checked against the nixpkgs
documentation only — `nix flake check` / `nix develop` /
`nix build` have not been run yet. Treat the NixOS path as
unverified until the first real run (and commit the generated
`flake.lock` then).*

### Build from source

```sh
git clone https://github.com/MoZoHuJa/ScarLiX-Studio.git
cd ScarLiX-Studio
npm ci
npm run tauri dev     # development run with hot reload
```

Release build and bundles (`.deb`, `.rpm`, AppImage on Linux,
depending on `bundle.targets`):

```sh
npm run tauri build
# artifacts in src-tauri/target/release/bundle/
```

The plain release binary lands in `src-tauri/target/release/` and can
be run directly. Frontend-only checks: `npm run check` (svelte-check)
and `npm test`; Rust workspace: `cargo test --workspace`.

> **glibc baseline:** build release artifacts on the oldest system you
> intend to support that still provides WebKitGTK 4.1 (Ubuntu 22.04 /
> Debian 12 are Tauri's suggested baselines). Building on a newer
> distribution raises the minimum glibc version and the result fails
> on older systems with errors like `GLIBC_2.33 not found` [3][4]. An
> AppImage bundles its libraries but not glibc, so the same rule
> applies to it [4].

### Compatibility

"Verified" means ScarLiX Studio itself was built/run there. Everything
else is *expected* from the Tauri 2 / GTK 3 / WebKitGTK 4.1 stack [1]
and has **not** been tested with ScarLiX Studio yet. Note the two
different questions: (a) does the app **window** open on a compositor,
and (b) is that compositor/shell a **customization target** of the
editor. Only niri + Noctalia is verified for both.

| Platform | App window | Customization target | Status |
| --- | --- | --- | --- |
| CachyOS, niri + Noctalia 5.8.0, x86_64 | Yes | Yes (Noctalia adapter, plugin scaffold) | **Verified** (hugox, 2026-12-22) |
| Arch Linux, niri/Hyprland | Expected (same pacman stack as CachyOS [1][5]) | niri + Hyprland 0.57.2 Lua module (offline verified on CachyOS) | Partially verified |
| Hyprland 0.57.2 (any distro) | Expected (GTK 3 Wayland client) | Yes — generated Lua module, `--verify-config` verified; live session owner-verified only | Partially verified |
| COSMIC | Expected (GTK 3 Wayland client; a COSMIC account exists on the dev machine but the GUI was not verified there) | ThemeBuilder .ron import, partial (1.12.0) | Format verified offline, live unverified |
| KDE Plasma (Wayland) | Expected | Not a target yet | Unverified |
| GNOME (Wayland) | Expected | Not a target yet | Unverified |
| X11 session | Expected to open via GTK 3 X11 backend, but Studio is a Wayland customization editor — compositor/shell features will not apply | No | Unverified |
| Debian 12+ / Ubuntu 22.04+ | Expected (`libwebkit2gtk-4.1-dev` available [3]) | Depends on compositor/shell | Unverified |
| Fedora (current) | Expected (`webkit2gtk4.1-devel` [1]) | Depends on compositor/shell | Unverified |
| openSUSE Tumbleweed/Leap | Expected (`webkit2gtk3-devel` = 4.1 API [1]) | Depends on compositor/shell | Unverified |
| NixOS | Expected via `flake.nix` dev shell / package [2][6] | Depends on compositor/shell | Unverified — flake in repo, not yet run with Nix |
| WebKitGTK 4.0 (libsoup2) | **No** — Tauri 2 requires the 4.1 API [1][3] | — | By design |
| GTK 4 / webkitgtk-6.0 | No — Tauri 2 on Linux is GTK 3 + WebKitGTK 4.1 [1] | — | By design |
| aarch64 (ARM64) | Expected: Tauri supports ARM Linux builds, but AppImage tooling (linuxdeploy) cannot cross-compile ARM AppImages — build natively or via QEMU [4] | Depends on compositor/shell | Unverified |
| x86_64 | Yes | Yes | **Verified** |
| Windows / macOS | Not supported — Linux/Wayland editor (Tauri itself is cross-platform, Studio is not) | No | By design |

**Blank/white window:** on some Wayland + GPU driver combinations
WebKitGTK's DMA-BUF renderer produces a blank window. Try:

```sh
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./scarlix-studio
```

Forcing `GDK_BACKEND=x11` is a last resort and is known to make
WebKitGTK render black on compositors that always expose Xwayland
(niri, Hyprland, sway) — prefer the DMA-BUF workaround there.
*Both workarounds are from general WebKitGTK/Tauri practice,
unverified for ScarLiX Studio.*

### Sources

1. Tauri 2 prerequisites (system packages per distribution, rustup,
   Node.js LTS): https://github.com/tauri-apps/tauri-docs/blob/v2/src/content/docs/start/prerequisites.mdx
2. NixOS Wiki — Tauri (dev shell, `cargo-tauri.hook`): https://wiki.nixos.org/wiki/Tauri
3. Tauri — Debian packaging (glibc baseline, Ubuntu 22.04 / Debian 12,
   `libwebkit2gtk-4.1-0` + `libgtk-3-0` runtime deps): https://v2.tauri.app/distribute/debian/
4. Tauri — AppImage (bundling, glibc, ARM cross-compile limit): https://tauri.app/distribute/appimage/
5. CachyOS is Arch-based, uses pacman: https://en.wikipedia.org/wiki/CachyOS
6. Nixpkgs `cargo-tauri.hook` (Tauri packaging in nixpkgs): https://nixos.org/manual/nixpkgs/stable/#tauri-hook
7. AUR submission guidelines (`-bin` naming, `.SRCINFO`): https://wiki.archlinux.org/title/AUR_submission_guidelines

---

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
            adapter SDK, Noctalia/Caelestia/DMS/Waybar/Quickshell/niri adapters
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
trust, shell switching, modes/widgets/AI/import/display), and
N–R add the Shell/Rice Studio editor, preset packages/gallery,
additional shell targets and dotfiles rice import. The first integration target is Noctalia on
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
