<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "./i18n";
  import {
    aiCredentialSet,
    isTauri,
    widgetSdkCatalog,
    widgetSdkFetchPlan,
    widgetSdkLayoutTest,
    widgetSdkServiceData,
    widgetSdkValidate,
  } from "./api";
  import {
    CAPABILITIES,
    initialLifecycleState,
    lifecycleTick,
    referenceLayout,
    serviceCatalog,
    validateContract,
    withWasmLayout,
  } from "./widgetSdkLogic.js";
  import type {
    LayoutResult,
    ServiceFetchPlan,
    ServiceWidgetCatalogEntry,
    ServiceWidgetData,
    WidgetContract,
  } from "./types";

  // Milestone W: widget SDK contracts + service catalog. Contracts
  // declare capabilities/permissions; validation is a hard gate.
  // Service data and API keys stay behind the local backend; the
  // frontend receives values and credential presence only.

  let { inDesktopShell }: { inDesktopShell: boolean } = $props();

  let catalog = $state<ServiceWidgetCatalogEntry[]>(serviceCatalog());
  let selectedId = $state("weather");
  let contractJson = $state("");
  let validationErrors = $state<string[]>([]);
  let validated = $state(false);
  let error = $state("");

  let widthPx = $state(800);
  let heightPx = $state(400);
  let componentCount = $state(6);
  let wasmLayout = $state<LayoutResult | null>(null);

  let lifecycle = $state(initialLifecycleState());
  let lifecycleClockMs = $state(0);
  let visible = $state(true);
  let inUse = $state(true);
  let lastDecision = $state<{ reason: string; shouldRun: boolean; shouldRefresh: boolean } | null>(null);

  let latitude = $state<number | null>(null);
  let longitude = $state<number | null>(null);
  let serviceData = $state<ServiceWidgetData | null>(null);
  let plan = $state<ServiceFetchPlan | null>(null);
  let credentialInput = $state("");
  let busy = $state(false);

  const selected = $derived(
    catalog.find((entry) => entry.id === selectedId) ?? catalog[0],
  );
  const parsedContract = $derived.by((): WidgetContract | null => {
    try {
      return JSON.parse(contractJson) as WidgetContract;
    } catch {
      return null;
    }
  });
  const reference = $derived(referenceLayout(widthPx, heightPx, componentCount));

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as { message?: string; issues?: { path: string; message: string }[] };
    if (err && typeof err.message === "string") {
      const issues = (err.issues ?? []).map((i) => `${i.path}: ${i.message}`).join("; ");
      return issues ? `${err.message} — ${issues}` : err.message;
    }
    return String(e);
  }

  function select(entry: ServiceWidgetCatalogEntry) {
    selectedId = entry.id;
    contractJson = JSON.stringify(entry.contract, null, 2);
    validationErrors = [];
    validated = false;
    serviceData = null;
    plan = null;
    wasmLayout = null;
    lifecycle = initialLifecycleState();
    lifecycleClockMs = 0;
    lastDecision = null;
  }

  onMount(() => {
    select(catalog[0]);
    if (inDesktopShell && isTauri()) {
      widgetSdkCatalog()
        .then((entries) => {
          if (entries.length > 0) {
            catalog = entries;
            select(entries.find((e) => e.id === selectedId) ?? entries[0]);
          }
        })
        .catch((e) => (error = errorMessage(e)));
    }
  });

  async function validate() {
    error = "";
    validated = false;
    if (!parsedContract) {
      validationErrors = ["contract: invalid JSON"];
      return;
    }
    if (inDesktopShell && isTauri()) {
      try {
        const report = await widgetSdkValidate(contractJson);
        validationErrors = report.errors.map((e) => `${e.path}: ${e.message}`);
        validated = report.valid;
      } catch (e) {
        error = errorMessage(e);
      }
    } else {
      validationErrors = validateContract(parsedContract);
      validated = validationErrors.length === 0;
    }
  }

  async function runWasmLayout() {
    if (!parsedContract) return;
    busy = true;
    error = "";
    try {
      wasmLayout = await widgetSdkLayoutTest(
        withWasmLayout(parsedContract),
        widthPx,
        heightPx,
        componentCount,
      );
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function tickLifecycle() {
    if (!parsedContract) return;
    lifecycleClockMs += 1000;
    const result = lifecycleTick(
      lifecycle,
      parsedContract.lifecycle,
      lifecycleClockMs,
      visible,
      inUse,
    );
    lifecycle = result.state;
    lastDecision = result.decision;
  }

  async function fetchData() {
    busy = true;
    error = "";
    try {
      serviceData = await widgetSdkServiceData(selected.id, latitude, longitude);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function checkPlan() {
    if (!parsedContract) return;
    busy = true;
    error = "";
    try {
      plan = await widgetSdkFetchPlan(parsedContract);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function saveCredential() {
    const reference = parsedContract?.service?.credentialRef;
    if (!reference || !credentialInput) return;
    busy = true;
    error = "";
    try {
      await aiCredentialSet(reference, credentialInput);
      credentialInput = "";
      await checkPlan();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function capabilityBackendOnly(id: string): boolean {
    return CAPABILITIES.find((c) => c.id === id)?.backendOnly ?? false;
  }
</script>

<section aria-labelledby="widget-sdk-heading">
  <h2 id="widget-sdk-heading">{$t("nav.widgetSdk")}</h2>
  <p class="muted">{$t("widgetSdk.intro")}</p>
  {#if !inDesktopShell}
    <p role="note">{$t("widgetSdk.outsideShell")}</p>
  {/if}
  {#if error}<p class="status-error" role="alert">{error}</p>{/if}

  <h3>{$t("widgetSdk.catalog")}</h3>
  <div class="row" role="group" aria-label={$t("widgetSdk.catalog")}>
    {#each catalog as entry (entry.id)}
      <button
        type="button"
        class="chip chip-button"
        aria-pressed={entry.id === selectedId}
        onclick={() => select(entry)}
      >
        {$t(`widgetSdk.catalog.${entry.id}.name`)} ·
        {$t(`widgetSdk.status.${entry.status}`)}
      </button>
    {/each}
  </div>
  <p>{$t(`widgetSdk.catalog.${selected.id}.desc`)}</p>
  <p class="muted">
    <span class="chip">{$t("widgetSdk.backendLocal")}</span>
    <span class="chip">
      {selected.requiresApiKey ? $t("widgetSdk.requiresApiKey") : $t("widgetSdk.noApiKey")}
    </span>
    <span class="chip">{selected.contract.id}</span>
  </p>

  <label>
    {$t("widgetSdk.contract")}
    <textarea bind:value={contractJson} rows="16" spellcheck="false"></textarea>
  </label>
  <div class="row">
    <button type="button" class="chip chip-button" onclick={() => void validate()}>
      {$t("widgetSdk.validate")}
    </button>
  </div>
  {#if validated}
    <p class="status-ok" role="status">{$t("widgetSdk.valid")}</p>
  {:else if validationErrors.length > 0}
    <p class="status-error" role="alert">{$t("widgetSdk.invalid")}</p>
    <ul>
      {#each validationErrors as message (message)}
        <li>{message}</li>
      {/each}
    </ul>
  {/if}

  {#if parsedContract}
    <p>
      {$t("widgetSdk.capabilities")}:
      {#each parsedContract.capabilities as capability (capability)}
        <span class="chip">
          {capability}{capabilityBackendOnly(capability) ? ` (${$t("widgetSdk.backendOnly")})` : ""}
        </span>
      {/each}
    </p>
    <p>
      {$t("widgetSdk.permissions")}:
      {#each parsedContract.permissions as permission (permission)}
        <span class="chip">{permission}</span>
      {/each}
    </p>
  {/if}

  <h3>{$t("widgetSdk.layout")}</h3>
  <p class="muted">{$t("widgetSdk.layoutIntro")}</p>
  <div class="row">
    <label>
      {$t("widgetSdk.width")}
      <input type="number" min="1" max="16384" bind:value={widthPx} />
    </label>
    <label>
      {$t("widgetSdk.height")}
      <input type="number" min="1" max="16384" bind:value={heightPx} />
    </label>
    <label>
      {$t("widgetSdk.components")}
      <input type="number" min="1" max="256" bind:value={componentCount} />
    </label>
  </div>
  {#if reference}
    <p role="status">
      {$t("widgetSdk.layoutReference", {
        columns: reference.columns,
        rows: reference.rows,
        gap: reference.gapPx,
        cellW: reference.cellWidthPx,
        cellH: reference.cellHeightPx,
      })}
    </p>
  {/if}
  <button
    type="button"
    class="chip chip-button"
    disabled={!inDesktopShell || busy || !parsedContract}
    onclick={() => void runWasmLayout()}
  >
    {$t("widgetSdk.layoutRunWasm")}
  </button>
  {#if wasmLayout}
    <p class="status-ok" role="status">
      {$t("widgetSdk.layoutWasmResult", {
        columns: wasmLayout.columns,
        rows: wasmLayout.rows,
        gap: wasmLayout.gapPx,
        cellW: wasmLayout.cellWidthPx,
        cellH: wasmLayout.cellHeightPx,
        fuel: wasmLayout.fuelConsumed,
      })}
    </p>
  {/if}

  <h3>{$t("widgetSdk.lifecycle")}</h3>
  <p class="muted">{$t("widgetSdk.lifecycleIntro")}</p>
  <div class="row">
    <label class="toggle-label">
      <input type="checkbox" bind:checked={visible} />
      {$t("widgetSdk.visible")}
    </label>
    <label class="toggle-label">
      <input type="checkbox" bind:checked={inUse} />
      {$t("widgetSdk.inUse")}
    </label>
    <button type="button" class="chip chip-button" onclick={tickLifecycle}>
      {$t("widgetSdk.tick")}
    </button>
  </div>
  <p role="status">
    {$t("widgetSdk.lifecycleState", {
      state: lifecycle.state,
      count: lifecycle.refreshCount,
      reason: lastDecision?.reason ?? "—",
      run: lastDecision ? String(lastDecision.shouldRun) : "—",
      refresh: lastDecision ? String(lastDecision.shouldRefresh) : "—",
    })}
  </p>

  <h3>{$t("widgetSdk.serviceData")}</h3>
  {#if selected.id === "weather"}
    <div class="row">
      <label>
        {$t("widgetSdk.latitude")}
        <input type="number" step="any" bind:value={latitude} />
      </label>
      <label>
        {$t("widgetSdk.longitude")}
        <input type="number" step="any" bind:value={longitude} />
      </label>
    </div>
  {/if}
  <button
    type="button"
    class="chip chip-button"
    disabled={!inDesktopShell || busy}
    onclick={() => void fetchData()}
  >
    {$t("widgetSdk.fetchData")}
  </button>
  {#if serviceData}
    <p role="status">{$t("widgetSdk.dataSource", { source: serviceData.source })}</p>
    <ul>
      {#each Object.entries(serviceData.values) as [provider, value] (provider)}
        <li><code>{provider}</code>: {String(value)}</li>
      {/each}
    </ul>
    {#if serviceData.missingProviders.length > 0}
      <p class="muted">
        {$t("widgetSdk.missing", { providers: serviceData.missingProviders.join(", ") })}
      </p>
    {/if}
  {/if}

  <h3>{$t("widgetSdk.apiKey")}</h3>
  <p class="muted">{$t("widgetSdk.apiKeyIntro")}</p>
  {#if parsedContract?.service?.credential === "api-key"}
    <p>
      {$t("widgetSdk.credentialRef", { ref: parsedContract.service.credentialRef ?? "—" })}
    </p>
    <div class="row">
      <input
        type="password"
        autocomplete="off"
        placeholder={$t("widgetSdk.credentialPlaceholder")}
        bind:value={credentialInput}
      />
      <button
        type="button"
        class="chip chip-button"
        disabled={!inDesktopShell || busy || !credentialInput}
        onclick={() => void saveCredential()}
      >
        {$t("widgetSdk.credentialSave")}
      </button>
      <button
        type="button"
        class="chip chip-button"
        disabled={!inDesktopShell || busy}
        onclick={() => void checkPlan()}
      >
        {$t("widgetSdk.checkPlan")}
      </button>
    </div>
  {:else}
    <p>{$t("widgetSdk.noCredential")}</p>
    <button
      type="button"
      class="chip chip-button"
      disabled={!inDesktopShell || busy || !parsedContract}
      onclick={() => void checkPlan()}
    >
      {$t("widgetSdk.checkPlan")}
    </button>
  {/if}
  {#if plan}
    {#if plan.ready}
      <p class="status-ok" role="status">
        {$t("widgetSdk.planReady", {
          backend: plan.backend,
          transport: plan.transport,
          sent: String(plan.keySentToFrontend),
        })}
      </p>
    {:else}
      <p class="status-warning" role="status">
        {$t("widgetSdk.planBlocked", { blockers: plan.blockers.join("; ") })}
      </p>
    {/if}
    {#if plan.credentialRequired}
      <p>{$t("widgetSdk.credentialPresent", { present: String(plan.credentialPresent) })}</p>
    {/if}
  {/if}
</section>
