# Example community adapter

A minimal ScarLiX Studio adapter built **only** on the public Adapter
SDK (`scarlix-adapter-sdk`) and the core project model
(`scarlix-core`). It exports SUDP theme colors as plain JSON.

Use it as a template for a real third-party adapter:

1. Copy this crate and rename it; keep dependencies limited to the SDK
   and core.
2. Implement `DesktopAdapter`: `manifest()` (declare capabilities and
   permissions honestly, claim only tested target versions),
   `detect_environment()` (read-only, never guess),
   `capabilities()` (per-capability status with notes),
   `validate_project()` (per-feature findings with reasons), and
   `plan_export()` (an immutable plan; planning never writes and
   never touches live target configuration).
3. Export through the shared plan/apply mechanism
   (`plan_file` + `apply_export_plan` in `scarlix-core`): the host
   shows the plan and diff, the user approves, only then files are
   written atomically inside the chosen directory.
4. Pass the contract checks (`scarlix_adapter_sdk::contract::
   run_contract_checks`) in your tests — see `src/lib.rs` here.
5. Verify the target's format from its official documentation and an
   installed copy before writing a mapper. Never guess a target's
   schema, paths, or CLI.

In the MVP, adapters are compiled in as built-ins (ADR-005): there is
no loading of native plugin libraries. External-process or WASM
adapters are future options behind the same contract.
