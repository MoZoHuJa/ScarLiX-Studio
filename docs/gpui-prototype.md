# GPUI prototype verdict (point 8, 2026-12-26)

Question: can GPUI carry a native Rust ScarLiX shell/widget runtime
beside Studio (whose GUI stays Tauri + Svelte — no migration)?

Prototype: `prototypes/gpui-shell/` — a layer-shell top bar with
workspace indicators, live clock and demo buttons, themed from the
Studio Midnight tokens. Built and tested on hugox; **not launched into
the live session**, so on-screen behaviour is unverified.

## Verified facts (primary sources, 2026-12-26)

- Current release is **GPUI 0.3.0** (crates.io, 2026-12-09, first from
  the standalone `zed-industries/gpui` repo; previous 0.2.2, 2025-10).
  `gpui` + `gpui_platform` are upgraded together. Licence of the
  published crates: **Apache-2.0** (checked in the downloaded crate
  manifest). Zed application/UI code is GPL and was not used.
- **Wayland layer-shell exists in 0.3.0**: `WindowKind::LayerShell`
  with `LayerShellOptions` (namespace, layer, anchor, exclusive zone,
  margins, keyboard interactivity) and a shipped `layer_shell` example.
  This removes the main blocker assumed in the 2026-12-25 analysis.
- GPUI is pre-1.0, breaking changes between releases are expected, and
  it tracks the latest stable Rust with no MSRV promise. The prototype
  pins `=0.3.0` for both crates.
- Linux rendering is wgpu/Vulkan with GPUI's own Wayland/X11 backends
  (no winit, no WebKitGTK).

## Measurements (hugox, rustc 1.100.1)

| Metric | GPUI prototype | Studio (Tauri) for scale |
| --- | --- | --- |
| Release binary | 28 MB (stripped) | 30.6 MB |
| Dependency tree | 587 crates (`cargo tree`) | 429 crates (cargo audit) |
| First release build | 6m01s, 1.5 GB `target/` | — |
| Incremental rebuild | ~3 s | — |
| Headless start (`--version`) | 6 ms | GTK init, no CLI |
| Logic tests | 5/5 (`cargo test --release`) | cargo 288/288, npm 37/37 |

Clippy `-D warnings` and `cargo fmt --check` clean. Dynamic links are
only libc/libm, xkbcommon and xcb — Wayland/Vulkan load at runtime.

## What GPUI brings

- A real layer-shell bar in ~250 lines of Rust, GPU-rendered, with
  flexbox/Tailwind-like styling that maps directly onto Studio tokens.
- Entity/state model and `cx.notify()` redraws fit a shell's
  event-driven widgets; timers via `background_executor` are trivial.
- No webview: no WebKitGTK scrollbar/overflow surprises, one language
  end to end, AccessKit accessibility built in.

## What is missing / risky

- **No ready widgets**: buttons, inputs, menus, tray, notifications
  are hand-rolled `div`s (or a community crate such as gpui-component,
  another fast-moving dependency). A real shell needs its own widget
  layer — that is the actual work, GPUI is only the renderer.
- **Huge dependency tree** (587 crates) and 28 MB binary for a bar:
  no size/startup win over the Tauri Studio binary; first builds and
  `cargo audit` surface grow accordingly.
- **Pre-1.0 API churn** driven by Zed/Delta needs; every bump is a
  migration review. Linux/Wayland issues are still being fixed
  upstream (multi-monitor, popup placement).
- Compositor integration (niri workspace IPC, window titles, tray
  StatusNotifier, notifications, lock screen) is entirely on us.
- Live behaviour on hugox (Vega 11 Vulkan, niri layer-shell, exclusive
  zone interplay with Noctalia) is **unverified** — the prototype was
  built and unit-tested headless only.

## Recommendation

Keep GPUI as the leading candidate for a **separate** native shell
runtime, but do not start it as a product yet: first the live
verification (point 3) should include launching this prototype in the
niri session and judging frame pacing, exclusive zone and input.
If that passes, build the shell as its own crate with a small own
widget layer over pinned GPUI, upgraded deliberately per release.
Studio's editor GUI remains Tauri + Svelte regardless.
