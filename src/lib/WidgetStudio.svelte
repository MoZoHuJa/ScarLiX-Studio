<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import {
    noctaliaPluginApi,
    permissionsList,
    widgetApplyExport,
    widgetCompatibilityReport,
    widgetPlanExport,
    widgetEvaluate,
    widgetSample,
    widgetTemplatesList,
    widgetValidate,
  } from "./api";
  import type {
    CompatibilityReport,
    ExportApplyReport,
    ExportPlan,
    PermissionInfo,
    PluginApiAssessment,
    PluginManifest,
    RenderModel,
    ThemeTokens,
    ValidationReport,
    WidgetDescriptor,
    WidgetTemplate,
  } from "./types";
  import ApplyTransaction from "./ApplyTransaction.svelte";
  import MonacoEditor from "./MonacoEditor.svelte";

  let {
    inDesktopShell,
    pluginJson,
    tokens = null,
  }: {
    inDesktopShell: boolean;
    pluginJson: string;
    tokens?: ThemeTokens | null;
  } = $props();

  // Widget layer gallery + render model (Milestone M2). Colors are
  // token roles resolved against the current theme; logic lives in
  // the core, this only draws the model. No widget code ever runs.
  let templates = $state<WidgetTemplate[]>([]);
  let renderModel = $state<RenderModel | null>(null);
  const sampleValues: Record<string, unknown> = {
    "clock.time": "21:47",
    "cpu.usage": 42,
    "memory.used": 8589934592,
    "memory.total": 137438953472,
    "battery.level": 86,
    "battery.charging": true,
    "media.title": "Midnight City",
    "media.playing": true,
    "weather.temperature": 4.5,
    "weather.condition": "Clear",
    "custom.text": "Ship Milestone M",
  };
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

  async function loadGallery() {
    if (!inDesktopShell) return;
    try {
      templates = await widgetTemplatesList();
    } catch {
      templates = [];
    }
  }
  async function useTemplate(template: WidgetTemplate) {
    text = JSON.stringify(template.descriptor, null, 2);
    onEdit();
    await evaluateCurrent(template.descriptor);
  }
  async function evaluateCurrent(descriptor: WidgetDescriptor) {
    if (!tokens) {
      renderModel = null;
      return;
    }
    try {
      renderModel = await widgetEvaluate(descriptor, sampleValues, tokens);
    } catch {
      renderModel = null;
    }
  }
  $effect(() => {
    void loadGallery();
  });
  $effect(() => {
    // Theme watching: when tokens change, re-evaluate so role colors
    // follow the theme without touching the descriptor.
    if (tokens && descriptor) void evaluateCurrent(descriptor);
  });

  let text = $state("");
  let loadError = $state("");
  let validation = $state<ValidationReport | null>(null);
  let validating = $state(false);
  let permissions = $state<PermissionInfo[]>([]);
  let compatibility = $state<CompatibilityReport | null>(null);
  let compatError = $state("");
  let exportTarget = $state("universal");
  // Noctalia plugin_api: the lowest plugin API level the plugin
  // requires (not the shell version). Tested range 3..=63 for
  // Noctalia 5.8.0.
  let pluginApi = $state<number | null>(3);
  let targetVersion = $state("");
  let assessment = $state<PluginApiAssessment | null>(null);
  let assessmentError = $state("");
  let lastApply = $state<ExportApplyReport | null>(null);
  let destPath = $state("");
  let plan = $state<ExportPlan | null>(null);
  let planStale = $state(false);
  let approveOverwrite = $state(false);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");
  let debounce: ReturnType<typeof setTimeout> | undefined;

  const descriptor = $derived.by((): WidgetDescriptor | null => {
    try {
      return JSON.parse(text) as WidgetDescriptor;
    } catch {
      return null;
    }
  });
  const plugin = $derived.by((): PluginManifest | null => {
    try {
      return JSON.parse(pluginJson) as PluginManifest;
    } catch {
      return null;
    }
  });
  const requiredPermissions = $derived(
    descriptor
      ? [...new Set((descriptor.data ?? []).map((d) => d.permission))].sort()
      : [],
  );
  const needsApproval = $derived(
    plan?.files.some((f) => f.action === "replace") ?? false,
  );

  // Assess plugin_api against the (optional) target Noctalia version
  // whenever the scaffold export inputs change.
  let assessmentSeq = 0;
  $effect(() => {
    const requiredApi = pluginApi;
    const target = targetVersion.trim() || null;
    if (
      !inDesktopShell ||
      exportTarget !== "scarlix.noctalia" ||
      requiredApi === null ||
      !Number.isInteger(requiredApi) ||
      requiredApi < 1
    ) {
      assessment = null;
      assessmentError = "";
      return;
    }
    const seq = ++assessmentSeq;
    const timer = setTimeout(async () => {
      try {
        const result = await noctaliaPluginApi(requiredApi, target);
        if (seq === assessmentSeq) {
          assessment = result;
          assessmentError = "";
        }
      } catch (e) {
        if (seq === assessmentSeq) {
          assessment = null;
          assessmentError = errorMessage(e);
        }
      }
    }, 300);
    return () => clearTimeout(timer);
  });

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as { message?: string; issues?: { path: string; message: string }[] };
    if (err && typeof err.message === "string") {
      const issues = (err.issues ?? []).map((i) => `${i.path}: ${i.message}`).join("; ");
      return issues ? `${err.message} — ${issues}` : err.message;
    }
    return String(e);
  }

  async function validate() {
    if (!inDesktopShell || !text.trim()) return;
    validating = true;
    try {
      validation = await widgetValidate(text);
    } catch (e) {
      validation = null;
      error = errorMessage(e);
    } finally {
      validating = false;
    }
  }

  function onEdit() {
    planStale = plan !== null;
    clearTimeout(debounce);
    debounce = setTimeout(() => void validate(), 400);
  }

  async function loadCompatibility() {
    if (!descriptor) return;
    compatError = "";
    try {
      compatibility = await widgetCompatibilityReport(descriptor);
    } catch (e) {
      compatibility = null;
      compatError = errorMessage(e);
    }
  }

  async function planExport() {
    if (!descriptor) return;
    busy = true;
    error = "";
    notice = "";
    try {
      plan = await widgetPlanExport(
        descriptor,
        exportTarget === "scarlix.noctalia" ? plugin : null,
        exportTarget,
        destPath.trim(),
        exportTarget === "scarlix.noctalia" ? pluginApi : null,
      );
      planStale = false;
      approveOverwrite = false;
    } catch (e) {
      plan = null;
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function applyExport() {
    if (!plan || planStale) return;
    busy = true;
    error = "";
    notice = "";
    try {
      const report = await widgetApplyExport(plan, approveOverwrite);
      notice =
        `Exported to ${report.destDir}: ${report.written.length} file(s) written, ${report.unchanged.length} unchanged` +
        (report.transactionId ? `; transaction ${report.transactionId}` : "") +
        `. Nothing was installed or executed.`;
      lastApply = report;
      plan = null;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  onMount(async () => {
    try {
      text = JSON.stringify(JSON.parse(await widgetSample()), null, 2);
      await validate();
    } catch (e) {
      loadError = errorMessage(e);
    }
    try {
      permissions = await permissionsList();
    } catch {
      permissions = [];
    }
  });
</script>

<section aria-labelledby="widget-studio-heading">
  <h2 id="widget-studio-heading">Widget Studio</h2>
  <p class="muted">
    Universal widget descriptor (intent only — data providers are allowlisted,
    arbitrary commands are rejected by the backend). Editing the sample does
    not modify any project on disk.
  </p>

  {#if templates.length}
    <h3>Gallery — layer under the shell</h3>
    <p class="muted">
      Templates declare intent only: allowlisted providers, color as a token
      role, placement under the shell. Perf class is an estimate from refresh
      rate, not a measurement.
    </p>
    <div class="gallery">
      {#each templates as template (template.id)}
        <button type="button" class="template" onclick={() => useTemplate(template)}>
          <strong>{template.name}</strong>
          <span class="muted">{template.description}</span>
          <span class="muted">
            {template.descriptor.layer?.anchor} · {template.descriptor.layer?.layer} layer ·
            perf {template.perfClass}
          </span>
        </button>
      {/each}
    </div>
  {/if}

  {#if loadError}
    <p class="status-error" role="alert">Sample widget unavailable: {loadError}</p>
  {:else}
    <MonacoEditor
      bind:value={text}
      language="json"
      ariaLabel="Widget descriptor JSON editor"
      onchange={onEdit}
    />
  {/if}

  {#if validating}
    <p aria-live="polite">Validating…</p>
  {:else if validation}
    {#if validation.valid}
      <p class="status-ok" aria-live="polite">Descriptor is valid.</p>
    {:else}
      <p class="status-error" role="alert">Descriptor diagnostics:</p>
      <ul>
        {#each validation.errors as issue (issue.path + issue.message)}
          <li><code>{issue.path}</code>: {issue.message}</li>
        {/each}
      </ul>
    {/if}
  {/if}

  {#if descriptor}
    <h3>Preview (mock approximation)</h3>
    <div
      class="widget-preview"
      role="img"
      aria-label="Mock preview of {descriptor.name}: {(descriptor.presentation?.components ?? [])
        .map((c) => c.label ?? c.type)
        .join(', ')}"
    >
      {#each descriptor.presentation?.components ?? [] as component, i (i)}
        {#if component.type === "separator"}
          <hr />
        {:else if component.type === "progress"}
          <div>
            <span>{component.label ?? component.valueBinding}</span>
            <progress max="100" value="42" aria-label="{component.label} placeholder value"></progress>
          </div>
        {:else}
          <div>
            <span>{component.label ?? component.type}</span>
            <strong>{component.valueBinding ? "—" : ""}</strong>
            {#if component.format}<span class="muted">({component.format})</span>{/if}
          </div>
        {/if}
      {/each}
      <p class="muted">
        Placeholder values; live data providers are not run in Studio.
        Refresh default {descriptor.refresh?.defaultIntervalMs} ms.
      </p>
    </div>

    {#if renderModel}
      <h3>Render model (core logic, sample values)</h3>
      <div class="widget-preview" aria-label="Evaluated widget preview">
        {#each renderModel.components as component, i (i)}
          <div style={component.color ? `color:${safeColor(component.color)}` : ""}>
            <span>{component.label ?? component.type}</span>
            <strong>{component.text}</strong>
            {#if component.colorRole}
              <span class="muted">role {component.colorRole}</span>
            {/if}
            {#if component.progress !== undefined && component.progress !== null}
              <progress max="1" value={component.progress}></progress>
            {/if}
          </div>
        {/each}
        {#if renderModel.missingProviders.length}
          <p class="muted">
            Missing values shown as dashes: {renderModel.missingProviders.join(", ")}
          </p>
        {/if}
      </div>
    {/if}

    <h3>Required permissions</h3>
    {#if requiredPermissions.length === 0}
      <p class="muted">None declared.</p>
    {:else}
      <ul>
        {#each requiredPermissions as permission (permission)}
          <li>
            <code>{permission}</code>
            — {permissions.find((p) => p.id === permission)?.description ??
              "unknown permission"}
          </li>
        {/each}
      </ul>
    {/if}

    <h3>Noctalia compatibility</h3>
    <button
      type="button"
      disabled={busy || !inDesktopShell || !validation?.valid}
      onclick={loadCompatibility}
    >
      Check compatibility report
    </button>
    {#if compatError}
      <p class="status-error" role="alert">{compatError}</p>
    {/if}
    {#if compatibility}
      <ul>
        {#each compatibility.findings as finding (finding.id)}
          <li>
            <strong>{finding.status}</strong>
            <code>{finding.featurePath}</code>: {finding.explanation}
          </li>
        {/each}
      </ul>
    {/if}

    <h3>Export</h3>
    {#if error}
      <p class="status-error" role="alert">{error}</p>
    {/if}
    {#if notice}
      <p class="status-ok" aria-live="polite">{notice}</p>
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
        Target
        <select bind:value={exportTarget} onchange={() => (planStale = plan !== null)}>
          <option value="universal">Universal SUDP descriptor</option>
          <option value="scarlix.noctalia">
            Noctalia plugin scaffold (uses Plugin Studio manifest)
          </option>
        </select>
      </label>
      {#if exportTarget === "scarlix.noctalia"}
        <label>
          plugin_api (lowest required plugin API level)
          <input
            type="number"
            min="1"
            step="1"
            bind:value={pluginApi}
            oninput={() => (planStale = plan !== null)}
          />
        </label>
        <p class="muted">
          plugin_api is the lowest plugin API level your plugin requires —
          it is not the Noctalia shell version. The tested range is
          3..=63 for Noctalia 5.8.0.
        </p>
        <label>
          Target Noctalia version (optional)
          <input
            bind:value={targetVersion}
            placeholder="5.8.0"
            autocomplete="off"
            spellcheck="false"
            oninput={() => (planStale = plan !== null)}
          />
        </label>
        {#if assessmentError}
          <p class="status-error" role="alert">
            Plugin API assessment unavailable: {assessmentError}
          </p>
        {:else if assessment}
          <p
            class={assessment.status === "compatible"
              ? "status-ok"
              : assessment.status === "incompatible"
                ? "status-error"
                : "status-warning"}
            aria-live="polite"
          >
            Plugin API: <strong>{assessment.status}</strong> — {assessment.message}
          </p>
          <p class="muted">
            Required level {assessment.requiredApi}, scaffold writes
            {assessment.scaffoldApi}, supported
            {assessment.minSupportedApi}..={assessment.maxSupportedApi},
            tested with Noctalia {assessment.testedNoctaliaVersion}
            {#if assessment.targetVersion}
              (target {assessment.targetVersion})
            {/if}.
          </p>
        {/if}
      {/if}
      <label>
        Destination directory
        <input
          bind:value={destPath}
          required
          placeholder="~/exports/my-widget"
          autocomplete="off"
          oninput={() => (planStale = plan !== null)}
        />
      </label>
      <button type="submit" disabled={busy || !inDesktopShell || !validation?.valid}>
        {busy ? "Working…" : "Plan export"}
      </button>
    </form>

    {#if plan}
      <h4>Export plan ({plan.adapterId})</h4>
      {#if planStale}
        <p class="status-warning" role="alert">
          Descriptor or destination changed since planning — plan again before applying.
        </p>
      {/if}
      <ul>
        {#each plan.files as file (file.relativePath)}
          <li><strong>{file.action}</strong> <code>{file.relativePath}</code></li>
        {/each}
      </ul>
      {#each plan.warnings ?? [] as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
      {#if needsApproval}
        <label class="approve">
          <input type="checkbox" bind:checked={approveOverwrite} />
          I approve replacing the existing files listed above.
        </label>
      {/if}
      <button
        type="button"
        disabled={busy || planStale || (needsApproval && !approveOverwrite)}
        onclick={applyExport}
      >
        {busy ? "Applying…" : "Apply export"}
      </button>
    {/if}
  {/if}
</section>

<style>
  .widget-preview {
    border: 1px solid var(--border, #343c50);
    border-radius: 10px;
    padding: 0.75rem 1rem;
    max-width: 22rem;
    display: grid;
    gap: 0.4rem;
  }
  .widget-preview progress {
    width: 100%;
  }
  .gallery {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(14rem, 1fr));
    gap: 0.75rem;
    margin: 0.75rem 0 1.25rem;
  }
  .template {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    text-align: left;
    padding: 0.9rem;
    border-radius: var(--studio-radius, 16px);
    border: 1px solid var(--studio-border);
    background: var(--studio-surface);
    color: var(--studio-text);
    cursor: pointer;
    font: inherit;
  }
  .template:hover {
    border-color: var(--studio-primary);
  }
</style>
