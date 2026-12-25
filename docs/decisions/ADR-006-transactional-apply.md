# ADR-006: Transactional Apply with Backup, Undo and Doctor

Status: accepted (Milestone G, 2026-12-23, approved by the owner).
Extends ADR-004; the plan/apply contract itself is unchanged.

Decision: Every apply that writes into a user-chosen destination
directory (universal theme export, adapter exports including the
Noctalia palette and plugin scaffold, package install and uninstall)
runs as a transaction in `scarlix-core::transaction`:

1. **Backup before the first write.** Files that would be replaced or
   deleted are copied to `<dest>/.scarlix-backups/<tx-id>/files/…`;
   `transaction.json` in the same directory records per path whether
   it existed and its SHA-256 before/after (`after: null` = deleted).
   The before-state is re-checked against the plan, so a stale plan
   cannot start a transaction (`TX_PLAN_STALE`).
2. **Atomic writes** exactly as ADR-004 (temp + rename, confined to
   the destination, symlink escapes refused). Explicit overwrite
   approval is still required before any existing file is replaced;
   backup and undo are additional safety, not a substitute.
3. **Rollback on failure.** If any write fails mid-apply, files
   already written are restored from backup and files the transaction
   created are removed, returning the destination to its pre-apply
   state.
4. **Undo.** `undo_last_transaction` reverses the most recent
   committed transaction, but only while every touched file still
   matches its recorded after-hash. A file changed since apply makes
   undo refuse (`TX_UNDO_CONFLICT`) instead of discarding the newer
   edit. Undo consumes the backup, so repeated undo walks backwards
   through earlier transactions.
5. **Managed-path manifest + doctor.** Each committed apply updates
   `<dest>/.scarlix-managed.json` (managed path → hash Studio last
   wrote). `doctor` is read-only and reports `ok` / `missing` /
   `modified` per managed path and `unmanaged` for files Studio did
   not write (informational; never deleted or adopted silently).

Reason: Analysis of 74 desktop-customization projects (2026-12-23)
showed the same pattern in every mature tool — diff → validate →
backup/checkpoint → atomic write of declared paths only → verify →
rollback/undo, plus a managed-path manifest and a doctor that
detects drift. The first broken configuration without a way back
costs more trust than any theme feature earns.

Consequences:

- Apply reports carry `transactionId` and `backupDir`; the UI shows
  Undo and Doctor next to every apply result.
- Destinations gain two clearly named Studio bookkeeping entries
  (`.scarlix-backups/`, `.scarlix-managed.json`). They live inside
  the destination so a transaction is self-contained across restarts
  and machines; doctor treats them as infrastructure, not content.
- Package uninstall now leaves the install directory in place
  holding its backup (with a warning) until the backup is undone or
  removed manually — deleting the backup automatically would defeat
  undo.
- Error codes are stable: `TX_PLAN_STALE`, `TX_PLAN_INVALID`,
  `TX_DEST_INVALID`, `TX_NOTHING_TO_UNDO`, `TX_UNDO_CONFLICT`,
  `TX_BACKUP_MISSING`, `TX_NOT_FOUND`, `TX_INVALID`.
- No new writes outside the destination; live target configuration
  is still never touched (ADR-004).
