# ADR-001: Tauri 2 + Svelte + Rust

Status: accepted (guide v0.1.0, §25). Date: 2026-12-20.

Decision: Use Tauri 2, Svelte 5, TypeScript and Rust.

Reason: Native desktop shell, Rust backend for safety-sensitive operations
(filesystem, validation, deterministic exports), modern UI framework and
separation of concerns.

Consequences: Must manage Rust/frontend IPC contracts and Linux WebView
(WebKitGTK 4.1) dependencies. Frontend never writes arbitrary paths; IPC
surface stays narrow and typed.
