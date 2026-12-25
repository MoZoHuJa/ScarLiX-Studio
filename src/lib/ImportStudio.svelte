<script lang="ts">
  import { t } from "./i18n";
  import { untrack } from "svelte";
  import { importApply, importPlan, importScan } from "./api";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import type {
    CommandError,
    ExportPlan,
    ImportReport,
    ThemeTokens,
  } from "./types";

  interface Props {
    inDesktopShell: boolean;
    onUseTokens: (tokens: ThemeTokens) => void;
  }
  let { inDesktopShell, onUseTokens }: Props = $props();

  // Dotfiles import (Milestone M4): read-only scan, license audit,
  // machine-specific highlights, appearance-only gate. Importing
  // writes into a project directory through the transactional
  // pipeline — never into live configuration.
  let sourcePath = $state("");
  let destPath = $state("");
  let report = $state<ImportReport | null>(null);
  let plan = $state<ExportPlan | null>(null);
  let approveOverwrite = $state(false);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");

  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void destPath;
    untrack(() => {
      if (plan) {
        plan = null;
        approveOverwrite = false;
      }
    });
  });
  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void sourcePath;
    untrack(() => {
      if (plan) {
        plan = null;
        approveOverwrite = false;
      }
    });
  });

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") return err.message;
    return String(e);
  }

  async function scan() {
    busy = true;
    error = "";
    notice = "";
    plan = null;
    try {
      report = await importScan(sourcePath);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function makePlan() {
    if (!report) return;
    busy = true;
    error = "";
    try {
      plan = await importPlan(report, destPath);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function apply() {
    if (!plan) return;
    busy = true;
    error = "";
    try {
      const applied = await importApply(plan, approveOverwrite);
      notice = $t("import.importedNotice", { files: applied.written.join(", ") });
      plan = null;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<section aria-labelledby="import-heading">
  <h2 id="import-heading">{$t("import.title")}</h2>
  <p class="muted">
    {$t("import.intro")}
  </p>

  {#if !inDesktopShell}
    <p class="muted">{$t("import.openInShell")}</p>
  {:else}
    <div class="row">
      <input
        placeholder={$t("import.dotfilesDirPlaceholder")}
        bind:value={sourcePath}
        aria-label={$t("import.dotfilesDirectory")}
      />
      <button type="button" disabled={busy || !sourcePath.trim()} onclick={scan}>
        {$t("import.scanReadOnly")}
      </button>
    </div>

    {#if report}
      <h3>
        {$t("import.formatLine", { format: report.format, count: report.fileCount })}
      </h3>
      <ul>
        {#each report.formatEvidence as evidence}<li>{evidence}</li>{/each}
      </ul>

      <p>
        <strong>{$t("import.licenseLabel")}</strong>
        {report.license.spdx ?? report.license.status}
        {#if report.license.file}({report.license.file}){/if}
        — {report.license.note}
      </p>

      {#if report.extractedRoles.length}
        <p>
          {$t("import.extractedRoles", { roles: report.extractedRoles.join(", ") })}
          <span class="muted">{$t("import.restFallback")}</span>
        </p>
        {#if report.tokens}
          <div class="swatches" aria-label={$t("import.extractedColors")}>
            {#each report.extractedRoles as role}
              <span
                class="swatch"
                style={`background:${safeColor(report.tokens.colors[role])}`}
                title={`${role} ${report.tokens.colors[role]}`}
              ></span>
            {/each}
          </div>
          <button type="button" onclick={() => report?.tokens && onUseTokens(report.tokens)}>
            {$t("import.useAsDraft")}
          </button>
        {/if}
      {/if}

      {#if report.highlights.length}
        <h4>{$t("import.machineValues")}</h4>
        <ul class="highlights">
          {#each report.highlights.slice(0, 20) as highlight}
            <li>
              <strong>{highlight.kind}</strong>
              {highlight.file}: <code>{highlight.excerpt}</code>
            </li>
          {/each}
        </ul>
        {#if report.highlights.length > 20}
          <p class="muted">{$t("import.andMore", { count: report.highlights.length - 20 })}</p>
        {/if}
      {/if}

      {#if report.excludedFiles.length}
        <p>
          {$t("import.excluded", { files: report.excludedFiles.join(", ") })}
        </p>
      {/if}
      {#each report.warnings as warning}
        <p class="muted">{warning}</p>
      {/each}

      <div class="row">
        <input
          placeholder={$t("import.projectDirPlaceholder")}
          bind:value={destPath}
          aria-label={$t("project.directory")}
        />
        <button
          type="button"
          disabled={busy || !destPath.trim() || !report.tokens}
          onclick={makePlan}
        >
          {$t("import.planIntoProject")}
        </button>
      </div>

      {#if plan}
        <p>
          {$t("import.planLine", {
            files: plan.files
              .map((f) => `${f.relativePath} (${f.action})`)
              .join(", "),
          })}
        </p>
        {#if plan.files.some((f) => f.action === "replace")}
          <label>
            <input type="checkbox" bind:checked={approveOverwrite} />
            {$t("import.approveReplace")}
          </label>
        {/if}
        <button type="button" disabled={busy} onclick={apply}>
          {$t("import.apply")}
        </button>
      {/if}
    {/if}
  {/if}
  {#if notice}<p role="status">{notice}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>

<style>
  .row {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
    margin: 0.75rem 0;
  }
  .row input {
    flex: 1;
    min-width: 16rem;
  }
  .swatches {
    display: flex;
    gap: 0.4rem;
    margin: 0.5rem 0;
  }
  .swatch {
    width: 2rem;
    height: 2rem;
    border-radius: 8px;
    border: 1px solid var(--studio-border);
  }
  .highlights code {
    word-break: break-all;
  }
  .error {
    color: var(--studio-danger);
  }
</style>
