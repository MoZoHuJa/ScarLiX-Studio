<script lang="ts">
  import { onMount } from "svelte";
  import {
    adapterDetectEnvironment,
    adapterGetCapabilities,
    adapterList,
    adapterOptionsSchema,
    adapterValidateProject,
  } from "./api";
  import type {
    AdapterEnvironment,
    AdapterManifest,
    CapabilityReport,
    CommandError,
    CompatibilityReport,
    OptionSchema,
    ProjectManifest,
    ThemeTokens,
  } from "./types";
  import ApplyTransaction from "./ApplyTransaction.svelte";
  import SchemaOptions from "./SchemaOptions.svelte";

  interface Props {
    manifest: ProjectManifest | null;
    tokens: ThemeTokens | null;
    inDesktopShell: boolean;
  }
  let { manifest, tokens, inDesktopShell }: Props = $props();

  let adapters = $state<AdapterManifest[]>([]);
  let selectedId = $state("");
  let capabilities = $state<CapabilityReport | null>(null);
  let environment = $state<AdapterEnvironment | null>(null);
  let report = $state<CompatibilityReport | null>(null);
  let busy = $state(false);
  let error = $state("");
  // Destination to check/undo (Milestone G). Adapter exports are
  // applied from Theme Studio; this checks any destination an apply
  // wrote to, including one from an earlier session.
  let transactionDest = $state("");
  // Schema-driven options (Milestone H2), declared by the adapter.
  let optionSchema = $state<OptionSchema | null>(null);
  let optionValues = $state<Record<string, unknown>>({});

  const selected = $derived(adapters.find((a) => a.id === selectedId) ?? null);

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") return err.message;
    return String(e);
  }

  async function loadDetails(id: string) {
    busy = true;
    error = "";
    capabilities = null;
    environment = null;
    report = null;
    optionSchema = null;
    optionValues = {};
    try {
      optionSchema = await adapterOptionsSchema(id);
      capabilities = await adapterGetCapabilities(id);
      environment = await adapterDetectEnvironment(id);
      if (manifest) {
        report = await adapterValidateProject(id, manifest, tokens);
      }
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  onMount(async () => {
    if (!inDesktopShell) return;
    busy = true;
    try {
      adapters = await adapterList();
      if (adapters.length > 0) {
        selectedId = adapters[0].id;
        await loadDetails(selectedId);
      }
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  });
</script>

<section aria-labelledby="adapter-heading">
  <h2 id="adapter-heading">Adapter Manager</h2>
  <p>
    Built-in adapters translate the universal SUDP project to a target.
    Compatibility is reported per feature — never as a single percentage.
    Exporting never writes into live target configuration.
  </p>

  {#if !inDesktopShell}
    <p role="note">Adapter information is unavailable outside the desktop shell.</p>
  {:else if error}
    <p class="status-error" role="alert">{error}</p>
  {:else if busy && adapters.length === 0}
    <p aria-live="polite">Loading adapters…</p>
  {:else}
    <label>
      Adapter
      <select
        bind:value={selectedId}
        onchange={() => void loadDetails(selectedId)}
        aria-label="Select adapter"
      >
        {#each adapters as adapter (adapter.id)}
          <option value={adapter.id}>{adapter.name} ({adapter.id})</option>
        {/each}
      </select>
    </label>

    {#if selected}
      <dl>
        <dt>Version / SDK</dt>
        <dd>{selected.version} / requires SDK {selected.sdkCompatibility}</dd>
        <dt>Description</dt>
        <dd>{selected.description}</dd>
        <dt>Trust</dt>
        <dd>
          {selected.entrypoint.kind} (compiled in; no native plugins are loaded)
        </dd>
        <dt>Permissions</dt>
        <dd>{selected.permissions.join(", ") || "none declared"}</dd>
        <dt>Targets</dt>
        <dd>
          {#each selected.targets as target (target.id)}
            {target.id}
            {#if target.version.tested.length > 0}
              — tested: {target.version.tested.join(", ")}
            {:else}
              — no tested version claimed
            {/if}
            {#if target.version.minimum && target.version.maximum}
              (declared support: {target.version.minimum} – {target.version.maximum})
            {/if}
          {/each}
        </dd>
        <dt>Theme export</dt>
        <dd>{selected.capabilities.theme.export ? "yes" : "no"}</dd>
      </dl>
    {/if}

    {#if busy}
      <p aria-live="polite">Loading adapter details…</p>
    {/if}

    {#if environment}
      <h3>Environment detection</h3>
      <p aria-live="polite">
        {#if environment.installed === null}
          Cannot determine whether {environment.targetId} is installed.
        {:else if environment.installed}
          {environment.targetId} {environment.version ?? "(version unknown)"} detected
          {environment.versionTested
            ? "— this version is tested."
            : "— this version is not in the tested list."}
        {:else}
          {environment.targetId} was not detected on this machine.
        {/if}
      </p>
      {#if environment.warning}
        <p class="status-warning" role="alert">{environment.warning}</p>
      {/if}
      {#each environment.details as detail (detail)}
        <p><code>{detail}</code></p>
      {/each}
    {/if}

    {#if optionSchema}
      <h3>{optionSchema.title}</h3>
      <p class="muted">
        Declared by the adapter as a schema (v{optionSchema.schemaVersion});
        Studio renders this form from it and the backend validates every
        value. Try-before-save: nothing is written here — options take
        effect when you plan an export in Theme Studio.
      </p>
      <SchemaOptions
        schema={optionSchema}
        bind:values={optionValues}
        {inDesktopShell}
      />
    {/if}

    {#if capabilities}
      <h3>Capabilities</h3>
      <ul aria-label="Adapter capabilities">
        {#each capabilities.capabilities as cap (cap.id)}
          <li>
            <code>{cap.id}</code>: <strong>{cap.status}</strong>
            {#if cap.note}— {cap.note}{/if}
          </li>
        {/each}
      </ul>
    {/if}

    <h3>Compatibility report</h3>
    {#if !manifest}
      <p>Create or open a project to see per-feature compatibility findings.</p>
    {:else if report}
      <p>
        Target {report.targetId}
        {#if report.targetVersion}(tested version {report.targetVersion}){/if}:
        {report.findings.filter((f) => f.status === "native").length} native,
        {report.findings.filter((f) => f.status === "adapted").length} adapted,
        {report.findings.filter((f) => f.status === "partial").length} partial,
        {report.findings.filter((f) => f.status === "unsupported").length} unsupported.
      </p>
      <ul aria-label="Compatibility findings">
        {#each report.findings as finding (finding.id)}
          <li>
            <code>{finding.featurePath}</code>: <strong>{finding.status}</strong>
            — {finding.explanation}
          </li>
        {/each}
      </ul>
    {:else if !busy}
      <p>No compatibility report loaded.</p>
    {/if}
  {/if}

  <h3>Apply transactions</h3>
  <p>
    Every apply records a transaction with a backup in its destination.
    Enter a destination an export was applied to (for example from
    Theme Studio, including in an earlier session) to check it with
    Doctor or undo its last apply.
  </p>
  <label>
    Destination directory
    <input
      bind:value={transactionDest}
      placeholder="~/exports/my-theme"
      autocomplete="off"
      spellcheck="false"
    />
  </label>
  {#if transactionDest.trim()}
    <ApplyTransaction destDir={transactionDest.trim()} {inDesktopShell} />
  {/if}
</section>
