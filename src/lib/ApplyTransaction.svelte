<script lang="ts">
  import { t } from "./i18n";
  import { applyDoctor, applyUndo } from "./api";
  import type { CommandError, DoctorReport, UndoReport } from "./types";

  interface Props {
    /** Destination directory of the apply (export dest / install dir). */
    destDir: string;
    /** Transaction recorded by the apply, if one was made. */
    transactionId?: string | null;
    backupDir?: string | null;
    inDesktopShell: boolean;
  }
  let {
    destDir,
    transactionId = null,
    backupDir = null,
    inDesktopShell,
  }: Props = $props();

  let busy = $state(false);
  let error = $state("");
  let undoReport = $state<UndoReport | null>(null);
  let doctorReport = $state<DoctorReport | null>(null);

  // A different destination/transaction invalidates earlier results,
  // and re-enables undo (it is disabled after a successful undo so a
  // second click cannot silently undo an earlier transaction too).
  let shownFor = $state("");
  $effect(() => {
    const key = `${destDir}|${transactionId ?? ""}`;
    if (key !== shownFor) {
      shownFor = key;
      error = "";
      undoReport = null;
      doctorReport = null;
    }
  });

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") {
      const list = (err.issues ?? [])
        .map((i) => `${i.path}: ${i.message}`)
        .join("; ");
      return list ? `${err.message} — ${list}` : err.message;
    }
    return String(e);
  }

  async function undoLastApply() {
    busy = true;
    error = "";
    try {
      undoReport = await applyUndo(destDir);
      doctorReport = null;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function runDoctor() {
    busy = true;
    error = "";
    try {
      doctorReport = await applyDoctor(destDir);
    } catch (e) {
      doctorReport = null;
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<div aria-label={$t("transaction.forPath", { path: destDir })}>
  {#if transactionId}
    <p class="muted">
      {$t("transaction.inPath", { id: transactionId, path: destDir })}
      {#if backupDir}{$t("transaction.backupIn", { path: backupDir })}{/if}
    </p>
  {/if}
  {#if error}
    <p class="status-error" role="alert">{error}</p>
  {/if}
  <div class="preview-buttons">
    <button
      type="button"
      disabled={busy || !inDesktopShell || !destDir.trim() || undoReport !== null}
      onclick={() => void undoLastApply()}
    >
      {busy ? $t("common.working") : $t("transaction.undoLast")}
    </button>
    <button
      type="button"
      disabled={busy || !inDesktopShell || !destDir.trim()}
      onclick={() => void runDoctor()}
    >
      {busy ? $t("common.working") : $t("transaction.doctor")}
    </button>
  </div>

  {#if undoReport}
    <p class="status-ok" aria-live="polite">
      {$t("transaction.undid", {
        id: undoReport.transactionId,
        path: undoReport.destDir,
        restored: undoReport.restored.length,
        restoredList: undoReport.restored.length
          ? ` (${undoReport.restored.join(", ")})`
          : "",
        removed: undoReport.removed.length,
        removedList: undoReport.removed.length
          ? ` (${undoReport.removed.join(", ")})`
          : "",
      })}
    </p>
  {/if}

  {#if doctorReport}
    {#if doctorReport.healthy}
      <p class="status-ok" aria-live="polite">
        {$t("transaction.doctorHealthy", { path: doctorReport.destDir })}
        {#if doctorReport.lastTransactionId}
          {$t("transaction.lastTransaction", { id: doctorReport.lastTransactionId })}
        {/if}
      </p>
    {:else}
      <p class="status-warning" role="alert">
        {$t("transaction.doctorUnhealthy", { path: doctorReport.destDir })}
        {#if doctorReport.lastTransactionId}
          {$t("transaction.lastTransaction", { id: doctorReport.lastTransactionId })}
        {/if}
      </p>
    {/if}
    {#if doctorReport.findings.length > 0}
      <ul aria-label={$t("transaction.doctorFindings")}>
        {#each doctorReport.findings as finding (finding.path + finding.status)}
          <li>
            <code>{finding.path}</code>: <strong>{finding.status}</strong>
            {#if finding.detail}— {finding.detail}{/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>
