<script lang="ts">
  import { t } from "./i18n";
  import { onMount } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import {
    captureDiff,
    captureImportValidate,
    captureNoctaliaLive,
    captureSnapshot,
    exportChecklist,
  } from "./api";
  import type {
    CaptureDiff,
    CapturedAppearance,
    ChecklistItem,
    CommandError,
    ProjectView,
    ThemeTokens,
    ValidationReport,
  } from "./types";
  import ThemePreview from "./ThemePreview.svelte";

  interface Props {
    /** Tokens of the open profile, for diff + fallback fill. */
    profileTokens: ThemeTokens | null;
    inDesktopShell: boolean;
    onSnapshot: (view: ProjectView) => void;
    onUseCaptured: (tokens: ThemeTokens) => void;
  }
  let { profileTokens, inDesktopShell, onSnapshot, onUseCaptured }: Props =
    $props();

  let captured = $state<CapturedAppearance | null>(null);
  let diff = $state<CaptureDiff | null>(null);
  let checklist = $state<ChecklistItem[]>([]);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");

  let snapshotName = $state("My Desktop");
  let snapshotId = $state("org.example.my-desktop");
  let snapshotPath = $state("~/projects/my-desktop");

  let importJson = $state("");
  let importReport = $state<ValidationReport | null>(null);

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") {
      const issues = (err.issues ?? [])
        .map((i) => `${i.path}: ${i.message}`)
        .join("; ");
      const base = err.code ? `[${err.code}] ${err.message}` : err.message;
      return issues ? `${base} — ${issues}` : base;
    }
    return String(e);
  }

  async function run(action: () => Promise<void>) {
    busy = true;
    error = "";
    notice = "";
    try {
      await action();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  onMount(async () => {
    if (!inDesktopShell) return;
    try {
      checklist = await exportChecklist();
    } catch {
      checklist = [];
    }
  });

  function captureLive() {
    void run(async () => {
      captured = await captureNoctaliaLive();
      diff = profileTokens
        ? await captureDiff(profileTokens, captured)
        : null;
      notice =
        Object.keys(captured.colors).length > 0
          ? $t("capture.capturedNotice", { label: captured.label, variant: captured.variant, source: captured.source })
          : $t("capture.liveUnknown");
    });
  }

  /** Captured colors over the profile (or alone when complete). */
  const capturedTokens = $derived.by((): ThemeTokens | null => {
    if (!captured || Object.keys(captured.colors).length === 0) return null;
    const base: ThemeTokens = profileTokens ?? {
      schemaVersion: "1.0.0",
      colors: {},
    };
    const colors = { ...base.colors, ...captured.colors };
    return Object.keys(colors).length >= 12
      ? { ...base, colors }
      : null;
  });

  function snapshot() {
    if (!captured) return;
    const capture = captured;
    void run(async () => {
      const view = await captureSnapshot(
        snapshotPath.trim(),
        snapshotId.trim(),
        snapshotName.trim(),
        capture,
        profileTokens,
      );
      notice = $t("capture.snapshotSaved", { name: view.summary.name });
      onSnapshot(view);
    });
  }

  function validateImport() {
    void run(async () => {
      importReport = await captureImportValidate(importJson);
    });
  }
</script>

<section aria-labelledby="capture-heading">
  <h2 id="capture-heading">{$t("capture.title")}</h2>
  <p class="muted">
    {$t("capture.intro")}
  </p>
  {#if error}<p class="status-error" role="alert">{error}</p>{/if}
  {#if notice}<p class="status-ok" aria-live="polite">{notice}</p>{/if}

  <button
    type="button"
    class="btn-apply"
    disabled={busy || !inDesktopShell}
    onclick={captureLive}
  >
    {busy ? $t("capture.capturing") : $t("capture.captureLive")}
  </button>

  {#if captured}
    <dl>
      <dt>{$t("common.source")}</dt>
      <dd>{captured.source} — {captured.label} ({captured.variant})</dd>
      <dt>{$t("capture.colorsCaptured")}</dt>
      <dd>{Object.keys(captured.colors).length} / 12</dd>
      {#if captured.unknownRoles && captured.unknownRoles.length > 0}
        <dt>{$t("capture.unmappedRoles")}</dt>
        <dd>{captured.unknownRoles.join(", ")}</dd>
      {/if}
    </dl>
    {#each captured.notes ?? [] as note (note)}
      <p class="status-warning">{note}</p>
    {/each}

    {#if capturedTokens && profileTokens}
      <div class="split-preview">
        <figure class="split-side">
          <figcaption>{$t("capture.yourProfile")}</figcaption>
          <ThemePreview tokens={profileTokens} label={$t("capture.profile")} />
        </figure>
        <figure class="split-side">
          <figcaption>{$t("capture.capturedDesktop")}</figcaption>
          <ThemePreview tokens={capturedTokens} label={captured.label} />
        </figure>
      </div>
    {:else if capturedTokens}
      <ThemePreview tokens={capturedTokens} label={captured.label} />
    {/if}

    {#if diff}
      <h3>{$t("capture.diffTitle", { count: diff.changedCount })}</h3>
      <ul class="capture-diff">
        {#each diff.entries as entry (entry.token)}
          <li class={entry.status === "changed" ? "changed" : ""}>
            <span
              class="diff-swatch"
              style="background: {safeColor(entry.profileValue, 'transparent')}"
              aria-hidden="true"
            ></span>
            <span
              class="diff-swatch"
              style="background: {safeColor(entry.capturedValue, 'transparent')}"
              aria-hidden="true"
            ></span>
            <code>{entry.token}</code>
            <span class="muted">
              {entry.profileValue ?? "—"} → {entry.capturedValue ?? $t("common.unknown")}
              ({entry.status})
            </span>
          </li>
        {/each}
      </ul>
    {/if}

    {#if capturedTokens}
      <div class="capture-actions">
        <button
          type="button"
          disabled={busy}
          onclick={() => capturedTokens && onUseCaptured(capturedTokens)}
        >
          {$t("capture.useColors")}
        </button>
      </div>
      <form
        onsubmit={(e) => {
          e.preventDefault();
          snapshot();
        }}
      >
        <h3>{$t("capture.snapshotTitle")}</h3>
        <label>
          {$t("common.name")}
          <input bind:value={snapshotName} required autocomplete="off" />
        </label>
        <label>
          {$t("project.idLabel")}
          <input bind:value={snapshotId} required autocomplete="off" />
        </label>
        <label>
          {$t("project.dirLabel")}
          <input bind:value={snapshotPath} required autocomplete="off" />
        </label>
        <button type="submit" disabled={busy || !inDesktopShell}>
          {busy ? $t("common.working") : $t("capture.snapshot")}
        </button>
      </form>
    {/if}
  {/if}

  <h3>{$t("capture.importCheck")}</h3>
  <p class="muted">
    {$t("capture.importCheckIntro")}
  </p>
  <label>
    {$t("capture.themeJson")}
    <textarea bind:value={importJson} rows="5" spellcheck="false"></textarea>
  </label>
  <button
    type="button"
    disabled={busy || !inDesktopShell || !importJson.trim()}
    onclick={validateImport}
  >
    {$t("capture.validateImport")}
  </button>
  {#if importReport}
    {#if importReport.valid}
      <p class="status-ok" aria-live="polite">
        {$t("capture.appearanceOnlySafe")}
      </p>
    {:else}
      <ul>
        {#each importReport.errors as issue (issue.path + issue.message)}
          <li class="status-error">
            <code>{issue.path}</code>: {issue.message}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}

  {#if checklist.length > 0}
    <h3>{$t("capture.neverTracked")}</h3>
    <ul class="checklist">
      {#each checklist as item (item.id)}
        <li class="check-pass">
          <strong>{item.label}</strong>
          {item.detail}
        </li>
      {/each}
    </ul>
  {/if}
</section>
