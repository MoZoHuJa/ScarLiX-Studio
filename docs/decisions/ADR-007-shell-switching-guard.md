# ADR-007: Shell Switching Guard, Lockfile and Automatic Rollback

Status: accepted (Milestone L, 2026-12-23, approved by the owner).

Decision: shell switching (`scarlix-core::shell`) is plan-first and
guard-gated, like every other consequential action in Studio:

1. **Dry-run is the default.** `SwitchGuard::default()` plans only.
   Execution requires `dry_run: false` from an explicit UI action.
2. **No stop without confirmation.** Stopping the running shell
   requires `confirmed_stop_current`, which the UI may set only from
   a deliberate confirmation control. The core re-checks the guard;
   the UI cannot bypass it.
3. **Exact PID only.** Studio signals only the PID it spawned or
   recorded in its state file. There is no kill-by-name/pattern API.
   A shell Studio did not start is never stopped by Studio.
4. **Lockfile.** One switch at a time (`shell-switch.lock.json`);
   a live holder blocks, a stale lock is replaced and reported.
   Release only removes our own token.
5. **Readiness + automatic rollback.** The target must pass its
   readiness probe (exact PID alive, or a verified IPC probe).
   Unknown readiness fails closed unless explicitly accepted. On
   failure the target is stopped (exact PID) and the previous shell
   is restarted and re-probed automatically.
6. **Verified bindings only.** Shell-agnostic actions resolve to a
   vendor argv only when the binding is verified from official
   sources; unverified bindings are displayed, never executed.
7. **Tests use mocks.** No test ever starts/stops a real shell.
