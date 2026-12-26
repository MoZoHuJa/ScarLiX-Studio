# ScarLiX GPUI shell prototype (point 8)

Standalone native-Rust bar/widget demo on **GPUI 0.3.0**, deliberately
outside the Studio workspace build (`exclude` in the root `Cargo.toml`,
own `Cargo.lock`). Studio's GUI stays Tauri + Svelte; this prototype only
answers whether GPUI can carry a future ScarLiX shell/widget runtime.
Verdict and measurements: `docs/gpui-prototype.md`.

## What it does

- Wayland **layer-shell top bar** by default (`WindowKind::LayerShell`,
  anchor top/left/right, exclusive zone 48px, namespace
  `scarlix-gpui-shell`); `--window` opens a normal window instead.
- Workspace indicators 1–5 (local state, click to switch — no niri IPC yet),
  live clock, accent toggle and a click counter, themed from the Studio
  Midnight tokens (`examples/themes/midnight/theme/tokens.json`).
- `--self-test` runs the headless logic check; `--help` / `--version`
  never open a window. It never touches the live desktop config.

## Build and run (hugox, verified 2026-12-26)

```bash
cd prototypes/gpui-shell
cargo build --release   # first build ~6 min, 587 crates in the tree
./target/release/scarlix-gpui-shell-prototype --self-test
./target/release/scarlix-gpui-shell-prototype           # layer-shell bar
./target/release/scarlix-gpui-shell-prototype --window  # normal window
cargo test --release    # 5 logic tests
```

GPUI is pre-1.0 and tracks latest stable Rust (built with rustc 1.100.1);
both `gpui` and `gpui_platform` are pinned `=0.3.0` and must be upgraded
together. GPUI crates are Apache-2.0; no Zed application (GPL) code is used.
