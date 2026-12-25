<script lang="ts">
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
          ? `Captured “${captured.label}” (${captured.variant}) from ${captured.source}. Nothing was written.`
          : "Live appearance is unknown from verified sources — see the notes. Nothing was guessed.";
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
      notice = `Snapshot saved as project “${view.summary.name}”. License is unset — choose one before packaging.`;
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
  <h2 id="capture-heading">Capture — theme from my desktop</h2>
  <p class="muted">
    Reads only verified Noctalia sources (your config directory and a
    custom palette file), read-only. Built-in, community and
    wallpaper palettes have no verified on-disk colors, so capture
    reports them as <em>unknown</em> instead of guessing. A manual
    change on your desktop shows up here as a proposal, not an error.
  </p>
  {#if error}<p class="status-error" role="alert">{error}</p>{/if}
  {#if notice}<p class="status-ok" aria-live="polite">{notice}</p>{/if}

  <button
    type="button"
    class="btn-apply"
    disabled={busy || !inDesktopShell}
    onclick={captureLive}
  >
    {busy ? "Capturing…" : "Capture live appearance"}
  </button>

  {#if captured}
    <dl>
      <dt>Source</dt>
      <dd>{captured.source} — {captured.label} ({captured.variant})</dd>
      <dt>Colors captured</dt>
      <dd>{Object.keys(captured.colors).length} / 12</dd>
      {#if captured.unknownRoles && captured.unknownRoles.length > 0}
        <dt>Unmapped roles</dt>
        <dd>{captured.unknownRoles.join(", ")}</dd>
      {/if}
    </dl>
    {#each captured.notes ?? [] as note (note)}
      <p class="status-warning">{note}</p>
    {/each}

    {#if capturedTokens && profileTokens}
      <div class="split-preview">
        <figure class="split-side">
          <figcaption>Your profile</figcaption>
          <ThemePreview tokens={profileTokens} label="Profile" />
        </figure>
        <figure class="split-side">
          <figcaption>Captured desktop</figcaption>
          <ThemePreview tokens={capturedTokens} label={captured.label} />
        </figure>
      </div>
    {:else if capturedTokens}
      <ThemePreview tokens={capturedTokens} label={captured.label} />
    {/if}

    {#if diff}
      <h3>Diff against your profile ({diff.changedCount} changed)</h3>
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
              {entry.profileValue ?? "—"} → {entry.capturedValue ?? "unknown"}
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
          Use captured colors in draft
        </button>
      </div>
      <form
        onsubmit={(e) => {
          e.preventDefault();
          snapshot();
        }}
      >
        <h3>Snapshot into a SUDP project</h3>
        <label>
          Name
          <input bind:value={snapshotName} required autocomplete="off" />
        </label>
        <label>
          Project id (reverse domain)
          <input bind:value={snapshotId} required autocomplete="off" />
        </label>
        <label>
          Directory (must be empty or not exist yet)
          <input bind:value={snapshotPath} required autocomplete="off" />
        </label>
        <button type="submit" disabled={busy || !inDesktopShell}>
          {busy ? "Working…" : "Snapshot capture"}
        </button>
      </form>
    {/if}
  {/if}

  <h3>Import check — appearance only, no commands</h3>
  <p class="muted">
    Paste a theme document to check it before importing:
    command/exec/script/autostart keys and secrets anywhere in it
    are rejected.
  </p>
  <label>
    Theme JSON
    <textarea bind:value={importJson} rows="5" spellcheck="false"></textarea>
  </label>
  <button
    type="button"
    disabled={busy || !inDesktopShell || !importJson.trim()}
    onclick={validateImport}
  >
    Validate import
  </button>
  {#if importReport}
    {#if importReport.valid}
      <p class="status-ok" aria-live="polite">
        Appearance only — safe to import.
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
    <h3>What is never tracked or exported</h3>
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
