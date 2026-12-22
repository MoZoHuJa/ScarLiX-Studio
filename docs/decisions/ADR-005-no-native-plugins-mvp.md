# ADR-005: No Arbitrary Native Plugins in MVP

Status: accepted (guide v0.1.0, §7.5/§25). Date: 2026-12-20.

Decision: Third-party executable adapters are not loaded as native dynamic
libraries in the MVP.

Reason: Rust trait objects are not a stable cross-compiler plugin ABI, and
untrusted native code in the core process is an unacceptable risk.

Consequences: Start with built-in Rust adapters. Later options, in order
of preference: external process adapters over a versioned IPC protocol
with restricted environment and explicit permissions; WASM adapters if
the runtime and capability restrictions mature.
