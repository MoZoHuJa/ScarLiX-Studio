<script lang="ts">
  import { t } from "./i18n";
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
  <h2 id="adapter-heading">{$t("adapter.title")}</h2>
  <p>
    {$t("adapter.intro")}
  </p>

  {#if !inDesktopShell}
    <p role="note">{$t("adapter.unavailableOutside")}</p>
  {:else if error}
    <p class="status-error" role="alert">{error}</p>
  {:else if busy && adapters.length === 0}
    <p aria-live="polite">{$t("adapter.loading")}</p>
  {:else}
    <label>
      {$t("adapter.adapter")}
      <select
        bind:value={selectedId}
        onchange={() => void loadDetails(selectedId)}
        aria-label={$t("adapter.select")}
      >
        {#each adapters as adapter (adapter.id)}
          <option value={adapter.id}>{adapter.name} ({adapter.id})</option>
        {/each}
      </select>
    </label>

    {#if selected}
      <dl>
        <dt>{$t("adapter.versionSdk")}</dt>
        <dd>{selected.version} / {$t("adapter.requiresSdk", { version: selected.sdkCompatibility })}</dd>
        <dt>{$t("common.description")}</dt>
        <dd>{selected.description}</dd>
        <dt>{$t("adapter.trust")}</dt>
        <dd>
          {$t("adapter.compiledIn", { kind: selected.entrypoint.kind })}
        </dd>
        <dt>{$t("adapter.permissions")}</dt>
        <dd>{selected.permissions.join(", ") || $t("adapter.noneDeclared")}</dd>
        <dt>{$t("adapter.targets")}</dt>
        <dd>
          {#each selected.targets as target (target.id)}
            {target.id}
            {#if target.version.tested.length > 0}
              {$t("adapter.testedVersions", { versions: target.version.tested.join(", ") })}
            {:else}
              {$t("adapter.noTestedVersion")}
            {/if}
            {#if target.version.minimum && target.version.maximum}
              {$t("adapter.declaredSupport", { min: target.version.minimum, max: target.version.maximum })}
            {/if}
          {/each}
        </dd>
        <dt>{$t("adapter.themeExport")}</dt>
        <dd>{selected.capabilities.theme.export ? $t("common.yes") : $t("common.no")}</dd>
      </dl>
    {/if}

    {#if busy}
      <p aria-live="polite">{$t("adapter.loadingDetails")}</p>
    {/if}

    {#if environment}
      <h3>{$t("adapter.envDetection")}</h3>
      <p aria-live="polite">
        {#if environment.installed === null}
          {$t("adapter.cannotDetermine", { target: environment.targetId })}
        {:else if environment.installed}
          {$t("adapter.detected", { target: environment.targetId, version: environment.version ?? $t("adapter.versionUnknown") })}
          {environment.versionTested
            ? $t("adapter.versionTested")
            : $t("adapter.versionNotTested")}
        {:else}
          {$t("adapter.notDetected", { target: environment.targetId })}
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
        {$t("adapter.schemaIntro", { version: optionSchema.schemaVersion })}
      </p>
      <SchemaOptions
        schema={optionSchema}
        bind:values={optionValues}
        {inDesktopShell}
      />
    {/if}

    {#if capabilities}
      <h3>{$t("adapter.capabilities")}</h3>
      <ul aria-label={$t("adapter.capabilitiesLabel")}>
        {#each capabilities.capabilities as cap (cap.id)}
          <li>
            <code>{cap.id}</code>: <strong>{cap.status}</strong>
            {#if cap.note}— {cap.note}{/if}
          </li>
        {/each}
      </ul>
    {/if}

    <h3>{$t("adapter.compatibilityReport")}</h3>
    {#if !manifest}
      <p>{$t("adapter.createOrOpen")}</p>
    {:else if report}
      <p>
        {$t("adapter.targetSummary", { target: report.targetId })}
        {#if report.targetVersion}{$t("adapter.testedVersionSuffix", { version: report.targetVersion })}{/if}:
        {$t("adapter.compatibilityCounts", {
          native: report.findings.filter((f) => f.status === "native").length,
          adapted: report.findings.filter((f) => f.status === "adapted").length,
          partial: report.findings.filter((f) => f.status === "partial").length,
          unsupported: report.findings.filter((f) => f.status === "unsupported").length,
        })}
      </p>
      <ul aria-label={$t("adapter.compatibilityFindings")}>
        {#each report.findings as finding (finding.id)}
          <li>
            <code>{finding.featurePath}</code>: <strong>{finding.status}</strong>
            — {finding.explanation}
          </li>
        {/each}
      </ul>
    {:else if !busy}
      <p>{$t("adapter.noReport")}</p>
    {/if}
  {/if}

  <h3>{$t("adapter.applyTransactions")}</h3>
  <p>
    {$t("adapter.transactionsIntro")}
  </p>
  <label>
    {$t("common.destinationDirectory")}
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
