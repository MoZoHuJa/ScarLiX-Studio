<script lang="ts">
  import { t } from "./i18n";
  import { untrack } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import {
    adapterApplyExport,
    adapterList,
    adapterOptionsSchema,
    adapterPlanExport,
    themeApplyExport,
    themePlanExport,
    themeValidate,
  } from "./api";
  import type {
    AdapterManifest,
    CommandError,
    ExportApplyReport,
    ExportPlan,
    OptionSchema,
    ProjectManifest,
    ThemeTokens,
    TokenMetadata,
    ValidationIssue,
  } from "./types";
  import ApplyTransaction from "./ApplyTransaction.svelte";
  import SchemaOptions from "./SchemaOptions.svelte";

  interface Props {
    tokens: ThemeTokens;
    metadata: TokenMetadata[];
    manifest: ProjectManifest;
    inDesktopShell: boolean;
    /** Reference tokens for the split comparison (Midnight sample). */
    referenceTokens?: ThemeTokens | null;
  }
  let {
    tokens = $bindable(),
    metadata,
    manifest,
    inDesktopShell,
    referenceTokens = null,
  }: Props = $props();

  let issues = $state<ValidationIssue[]>([]);
  let validationError = $state("");
  let validating = $state(false);

  // --- Export plan/apply (ADR-004: plan first, explicit approval) ---
  let destPath = $state("");
  let plan = $state<ExportPlan | null>(null);
  let planSnapshot = $state("");
  let approveOverwrite = $state(false);
  let exportBusy = $state(false);
  let exportError = $state("");
  let exportNotice = $state("");
  // Last successful apply, for undo/doctor (Milestone G).
  let lastApply = $state<ExportApplyReport | null>(null);
  // Export target: "universal" or an adapter id (Milestone D).
  let exportTarget = $state("universal");
  let adapters = $state<AdapterManifest[]>([]);
  // Schema-driven export options for the selected adapter (H2).
  let optionSchema = $state<OptionSchema | null>(null);
  let optionValues = $state<Record<string, unknown>>({});
  $effect(() => {
    const target = exportTarget;
    optionSchema = null;
    optionValues = {};
    if (!inDesktopShell || target === "universal") return;
    adapterOptionsSchema(target)
      .then((schema) => {
        if (exportTarget === target) optionSchema = schema;
      })
      .catch(() => (optionSchema = null));
  });
  $effect(() => {
    if (!inDesktopShell || adapters.length > 0) return;
    adapterList()
      .then((list) => (adapters = list))
      .catch(() => (adapters = []));
  });

  const groups = $derived([...new Set(metadata.map((m) => m.group))]);
  const needsApproval = $derived(
    plan !== null && plan.files.some((f) => f.action === "replace"),
  );
  const planStale = $derived(
    plan !== null &&
      planSnapshot !==
      JSON.stringify({ manifest, tokens, destPath, exportTarget, optionValues }),
  );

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
    void exportTarget;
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
    if (err && typeof err.message === "string") {
      const list = (err.issues ?? [])
        .map((i) => `${i.path}: ${i.message}`)
        .join("; ");
      return list ? `${err.message} — ${list}` : err.message;
    }
    return String(e);
  }

  function getValue(path: string): string | number | undefined {
    const [group, key] = path.split(".");
    if (group === "colors") return tokens.colors[key];
    const section = tokens[group as keyof ThemeTokens] as
      | Record<string, string | number | undefined>
      | undefined;
    return section?.[key];
  }

  function setValue(path: string, value: string | number | undefined) {
    const next: ThemeTokens = JSON.parse(JSON.stringify(tokens));
    const [group, key] = path.split(".");
    if (group === "colors") {
      if (value === undefined) delete next.colors[key];
      else next.colors[key] = String(value);
    } else {
      const sections = next as unknown as Record<
        string,
        Record<string, string | number | undefined> | undefined
      >;
      const section = (sections[group] ??= {});
      if (value === undefined || value === "") delete section[key];
      else section[key] = value;
    }
    tokens = next;
  }

  function hex6(value: string | number | undefined): string {
    const text = String(value ?? "#000000");
    return /^#[0-9a-fA-F]{6}/.test(text) ? text.slice(0, 7) : "#000000";
  }

  function issueFor(path: string): string | undefined {
    return issues.find((i) => i.path === path)?.message;
  }

  // Backend validation on every edit (debounced). The backend is the
  // authority; the UI only displays its issues next to the fields.
  let validationTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const snapshot = JSON.stringify(tokens);
    if (!inDesktopShell) return;
    clearTimeout(validationTimer);
    validationTimer = setTimeout(async () => {
      validating = true;
      try {
        const report = await themeValidate(JSON.parse(snapshot) as ThemeTokens);
        issues = report.errors;
        validationError = "";
      } catch (e) {
        validationError = errorMessage(e);
      } finally {
        validating = false;
      }
    }, 300);
    return () => clearTimeout(validationTimer);
  });

  function previewStyleFor(t: ThemeTokens): string {
    return [
      `--preview-background: ${safeColor(t.colors.background, "#10131c")}`, 
      `--preview-surface: ${safeColor(t.colors.surface, "#191e2b")}`,
      `--preview-surface-elevated: ${safeColor(t.colors.surfaceElevated, "#242b3b")}`,
      `--preview-primary: ${safeColor(t.colors.primary, "#9b87ff")}`,
      `--preview-secondary: ${safeColor(t.colors.secondary, "#59d6d1")}`,
      `--preview-accent: ${safeColor(t.colors.accent, "#f0b66a")}`,
      `--preview-text: ${safeColor(t.colors.text, "#f1f1f8")}`,
      `--preview-text-muted: ${safeColor(t.colors.textMuted, "#a7aec0")}`,
      `--preview-border: ${safeColor(t.colors.border, "#343c50")}`,
      `--preview-success: ${safeColor(t.colors.success, "#63c995")}`,
      `--preview-warning: ${safeColor(t.colors.warning, "#e8b75a")}`,
      `--preview-danger: ${safeColor(t.colors.danger, "#e47783")}`,
      `--preview-radius: ${safeNumber(t.shape?.radiusMedium, 0, 128, 10)}px`,
      `--preview-radius-small: ${safeNumber(t.shape?.radiusSmall, 0, 128, 6)}px`,
      `--preview-border-width: ${safeNumber(t.shape?.borderWidth, 0, 32, 1)}px`,
      `--preview-spacing: ${safeNumber(t.spacing?.md, 0, 256, 12)}px`,
      `--preview-font-size: ${safeNumber(t.typography?.sizeBase, 8, 32, 14)}px`,
      `--preview-font-family: ${safeFontFamily(t.typography?.family)}`,
      `--preview-panel-opacity: ${safeNumber(t.effects?.panelOpacity, 0, 1, 1)}`,
    ].join("; ");
  }
  const previewStyle = $derived(previewStyleFor(tokens));
  const referenceStyle = $derived(
    referenceTokens ? previewStyleFor(referenceTokens) : previewStyle,
  );

  async function planExport() {
    exportBusy = true;
    exportError = "";
    exportNotice = "";
    approveOverwrite = false;
    try {
      plan =
        exportTarget === "universal"
          ? await themePlanExport(manifest, tokens, destPath.trim())
          : await adapterPlanExport(
              exportTarget,
              manifest,
              tokens,
              destPath.trim(),
              optionValues,
            );
      planSnapshot = JSON.stringify({
        manifest,
        tokens,
        destPath,
        exportTarget,
        optionValues,
      });
    } catch (e) {
      plan = null;
      exportError = errorMessage(e);
    } finally {
      exportBusy = false;
    }
  }

  async function applyExport() {
    if (!plan || planStale) return;
    exportBusy = true;
    exportError = "";
    exportNotice = "";
    try {
      const report =
        plan.adapterId === "scarlix.universal"
          ? await themeApplyExport(plan, approveOverwrite)
          : await adapterApplyExport(plan, approveOverwrite);
      exportNotice =
        $t("common.exportedToPrefix", { path: report.destDir }) +
        (report.written.length
          ? $t("common.wroteFiles", { files: report.written.join(", ") })
          : $t("common.nothingToWrite")) +
        (report.unchanged.length
          ? $t("common.unchangedFiles", { files: report.unchanged.join(", ") })
          : "") +
        (report.transactionId
          ? $t("common.transactionSuffix", { id: report.transactionId })
          : "") +
        ".";
      lastApply = report;
      plan = null;
      approveOverwrite = false;
    } catch (e) {
      exportError = errorMessage(e);
    } finally {
      exportBusy = false;
    }
  }
</script>

<section aria-labelledby="theme-studio-heading">
  <h2 id="theme-studio-heading">{$t("nav.themeStudio")}</h2>
  <p>
    {$t("theme.intro")}
  </p>
  {#if validating}
    <p aria-live="polite">{$t("theme.validatingTokens")}</p>
  {:else if validationError}
    <p class="status-error" role="alert">Validation unavailable: {validationError}</p>
  {:else if issues.length > 0}
    <p class="status-error" role="alert">
      {issues.length} token issue(s) — see the fields below.
    </p>
  {:else}
    <p class="status-ok" aria-live="polite">{$t("theme.tokensValid")}</p>
  {/if}

  {#each groups as group (group)}
    <fieldset>
      <legend>{group}</legend>
      <div class="token-grid">
        {#each metadata.filter((m) => m.group === group) as field (field.path)}
          <div class="token-field">
            <label for="token-{field.path}">
              {field.label}{field.required ? " *" : ""}
              <code>{field.path}</code>
            </label>
            {#if field.kind === "color"}
              <div class="color-inputs">
                <input
                  id="token-{field.path}"
                  type="color"
                  value={hex6(getValue(field.path))}
                  aria-label={$t("common.colorPickerLabel", { label: field.label })}
                  oninput={(e) => setValue(field.path, e.currentTarget.value)}
                />
                <input
                  type="text"
                  value={String(getValue(field.path) ?? "")}
                  aria-label={$t("common.hexValueLabel", { label: field.label })}
                  autocomplete="off"
                  spellcheck="false"
                  oninput={(e) => setValue(field.path, e.currentTarget.value)}
                />
              </div>
            {:else if field.kind === "number"}
              <input
                id="token-{field.path}"
                type="number"
                min={field.min}
                max={field.max}
                step={field.step}
                value={getValue(field.path) ?? ""}
                oninput={(e) =>
                  setValue(
                    field.path,
                    e.currentTarget.value === ""
                      ? undefined
                      : Number(e.currentTarget.value),
                  )}
              />
            {:else}
              <input
                id="token-{field.path}"
                type="text"
                value={String(getValue(field.path) ?? "")}
                autocomplete="off"
                oninput={(e) => setValue(field.path, e.currentTarget.value)}
              />
            {/if}
            {#if issueFor(field.path)}
              <p class="field-error" role="alert">{issueFor(field.path)}</p>
            {/if}
          </div>
        {/each}
      </div>
    </fieldset>
  {/each}

  <h3>{$t("theme.previewApprox")}</h3>
  <p>
    {$t("theme.splitIntro")}
  </p>
  {#snippet mockPanel(style: string, label: string)}
    <div class="preview" style={style} aria-label="{label} theme token preview">
      <div class="preview-panel">
        <span class="preview-dot preview-dot-primary"></span>
        <span class="preview-panel-title">{$t("theme.panel")}</span>
        <span class="preview-muted">12:00</span>
      </div>
      <div class="preview-card">
        <p class="preview-card-title">{$t("theme.cardTitle")}</p>
        <p class="preview-muted">{$t("theme.mutedText")}</p>
        <div class="preview-buttons">
          <button type="button" class="preview-btn preview-btn-primary">{$t("theme.primary")}</button>
          <button type="button" class="preview-btn preview-btn-secondary">{$t("theme.secondary")}</button>
          <button type="button" class="preview-btn preview-btn-accent">{$t("theme.accent")}</button>
        </div>
        <p class="preview-status">
          <span class="preview-success">{$t("theme.success")}</span>
          <span class="preview-warning">{$t("theme.warning")}</span>
          <span class="preview-danger">{$t("theme.danger")}</span>
        </p>
      </div>
      <div class="preview-swatches" aria-hidden="true">
        <span style="background: var(--preview-primary)"></span>
        <span style="background: var(--preview-secondary)"></span>
        <span style="background: var(--preview-accent)"></span>
        <span style="background: var(--preview-surface-elevated)"></span>
        <span style="background: var(--preview-border)"></span>
      </div>
    </div>
  {/snippet}
  <div class="split-preview">
    <figure class="split-side">
      <figcaption>{$t("theme.referenceMidnight")}</figcaption>
      {@render mockPanel(referenceStyle, $t("theme.reference"))}
    </figure>
    <figure class="split-side">
      <figcaption>{$t("common.yourDraft")}</figcaption>
      {@render mockPanel(previewStyle, $t("common.draft"))}
    </figure>
  </div>

  <h3>{$t("theme.export")}</h3>
  <p>
    {$t("theme.exportIntro")}
  </p>
  {#if exportError}
    <p class="status-error" role="alert">{exportError}</p>
  {/if}
  {#if exportNotice}
    <p class="status-ok" aria-live="polite">{exportNotice}</p>
  {/if}
  {#if lastApply}
    <ApplyTransaction
      destDir={lastApply.destDir}
      transactionId={lastApply.transactionId}
      backupDir={lastApply.backupDir}
      {inDesktopShell}
    />
  {/if}
  <form
    onsubmit={(e) => {
      e.preventDefault();
      void planExport();
    }}
  >
    <label>
      {$t("common.exportTarget")}
      <select bind:value={exportTarget} aria-label={$t("common.exportTarget")}>
        <option value="universal">{$t("theme.universalSudp")}</option>
        {#each adapters as adapter (adapter.id)}
          <option value={adapter.id}>{adapter.name}</option>
        {/each}
      </select>
    </label>
    {#if optionSchema}
      <div class="export-options">
        <h4>{optionSchema.title}</h4>
        <SchemaOptions
          schema={optionSchema}
          bind:values={optionValues}
          {inDesktopShell}
        />
      </div>
    {/if}
    <label>
      {$t("common.exportDirectory")}
      <input
        bind:value={destPath}
        required
        placeholder="~/exports/my-theme"
        autocomplete="off"
      />
    </label>
    <button type="submit" disabled={exportBusy || !inDesktopShell}>
      {exportBusy ? $t("common.working") : $t("common.planExport")}
    </button>
  </form>

  {#if plan}
    <h4>{$t("common.exportPlanFor", { path: plan.destDir })}</h4>
    {#each plan.warnings ?? [] as warning (warning)}
      <p class="status-warning" role="note">{warning}</p>
    {/each}
    <ul aria-label={$t("common.plannedExportFiles")}>
      {#each plan.files as file (file.relativePath)}
        <li>
          <code>{file.relativePath}</code> — {file.action}
          <span class="muted">(sha256 {file.contentHash.slice(0, 12)}…)</span>
          {#if file.diff && file.diff.length > 0}
            <ul aria-label={$t("theme.tokenChangesIn", { path: file.relativePath })}>
              {#each file.diff as diff (diff.path)}
                <li>
                  <code>{diff.path}</code> {diff.change}:
                  {diff.oldValue ?? "—"} → {diff.newValue ?? "—"}
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
    {#if planStale}
      <p class="status-warning" role="alert">
        {$t("theme.planStale")}
      </p>
    {/if}
    {#if needsApproval}
      <label class="approve">
        <input type="checkbox" bind:checked={approveOverwrite} />
        {$t("common.approveReplace")}
      </label>
    {/if}
    <button
      type="button"
      class="btn-apply"
      disabled={exportBusy || planStale || (needsApproval && !approveOverwrite)}
      onclick={() => void applyExport()}
    >
      {exportBusy ? $t("common.applying") : $t("common.applyExport")}
    </button>
  {/if}
</section>
