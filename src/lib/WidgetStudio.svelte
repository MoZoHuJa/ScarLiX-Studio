<script lang="ts">
  import { onMount } from "svelte";
  import {
    permissionsList,
    widgetApplyExport,
    widgetCompatibilityReport,
    widgetPlanExport,
    widgetSample,
    widgetValidate,
  } from "./api";
  import type {
    CompatibilityReport,
    ExportPlan,
    PermissionInfo,
    PluginManifest,
    ValidationReport,
    WidgetDescriptor,
  } from "./types";
  import MonacoEditor from "./MonacoEditor.svelte";

  let {
    inDesktopShell,
    pluginJson,
  }: { inDesktopShell: boolean; pluginJson: string } = $props();

  let text = $state("");
  let loadError = $state("");
  let validation = $state<ValidationReport | null>(null);
  let validating = $state(false);
  let permissions = $state<PermissionInfo[]>([]);
  let compatibility = $state<CompatibilityReport | null>(null);
  let compatError = $state("");
  let exportTarget = $state("universal");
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
      notice = `Exported to ${report.destDir}: ${report.written.length} file(s) written, ${report.unchanged.length} unchanged. Nothing was installed or executed.`;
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
</style>
