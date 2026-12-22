# Plugin Testing Strategy (guide §10.4, Milestone E)

Status: policy and plan. Today ScarLiX Studio executes **no**
plugin code at all — not on project open, not during validation,
not during export, not in tests. Generated Luau is inert text for
user review. This document records how isolated plugin testing
will work when it is built, and what it will not claim.

## Current state (Milestone E)

- Universal plugin manifests and widget descriptors are validated
  as data in `scarlix-core` (schema mirror, permission vocabulary,
  entrypoint path safety, no command-execution keys in widgets).
- The Noctalia scaffold is generated text (`plugin.toml`,
  `widget.luau`, translations) exported through the ADR-004
  plan/apply flow into a user-chosen directory.
- The only upstream checker used is Noctalia's own offline
  `noctalia plugins lint`, run manually during development
  verification — it parses and cross-checks, it does not run the
  plugin. Studio does not invoke it automatically.
- Installing or enabling a plugin in Noctalia is always a
  separate, explicit user action outside Studio.

## Future isolated test execution

When a "test plugin" feature is built, it must satisfy all of:

1. **Explicit approval per run.** Opening, validating, exporting
   or AI-generating a plugin never runs it. A test run is a
   distinct user action naming the exact plugin directory.
2. **Separate process, never in-process.** No third-party code in
   the Studio process (ADR-005). A dedicated runner process with
   a versioned IPC protocol, started per test session and killed
   afterwards.
3. **Restricted environment.** Empty/allowlisted environment
   variables, a throwaway working directory, no access to the
   user's real desktop configuration, no network by default
   (opt-in per declared `network.http` permission).
4. **Resource limits.** Wall-clock timeout per call and per
   session, output size caps, memory limit where the platform
   supports it (cgroups/rlimit), CPU budget. A timeout is a test
   failure with a clear report, not a hang.
5. **Filesystem confinement.** Read-only view of the plugin
   directory, writes only to the throwaway directory; path
   traversal and symlink escapes refused the same way as export.
6. **Permission gating.** The runner only exposes host
   capabilities matching the manifest's declared permissions
   (guide §15.3 vocabulary); undeclared capability use fails the
   test loudly, mirroring Noctalia's undeclared-setting behavior.
7. **Deterministic fixtures.** Fake data providers (fixed CPU/
   memory/clock values) so widget output is reproducible; golden
   comparisons review changes deliberately.
8. **Audit.** Test runs are recorded locally (plugin id, version,
   hash of entry files, result) without logging secrets or full
   prompts.

## Honest limits

Process isolation is **not** a perfect security boundary. A
malicious plugin running as the user can still attempt kernel or
runtime exploits, read anything the user can read if confinement
fails, and abuse any capability it was granted. That is why
Noctalia itself documents plugins as trusted code, and why Studio
treats enabling a plugin as equivalent to running a user-owned
script: the review step (manifest, permissions, generated source,
compatibility report) is the primary defense, isolation only
reduces blast radius during testing.

Stronger options (WASM sandbox, bubblewrap/systemd sandboxing,
separate user account) will be evaluated before any test-execution
feature ships; until then, the safe default stands: **no
execution**.
