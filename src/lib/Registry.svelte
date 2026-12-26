<script lang="ts">
  import { t } from "./i18n";
  import { onMount, untrack } from "svelte";
  import {
    registryFetch,
    registryInstallApply,
    registryInstallPlan,
    registrySourceAdd,
    registrySourceRemove,
    registrySourcesList,
  } from "./api";
  import type {
    CommandError,
    RegistryEntryView,
    RegistryFetch,
    RegistryInstallPlan,
    RegistrySource,
  } from "./types";

  interface Props {
    inDesktopShell: boolean;
  }
  let { inDesktopShell }: Props = $props();

  let sourcesPath = $state("~/.config/scarlix-studio/registry-sources.json");
  let sources = $state<RegistrySource[]>([]);
  let selectedId = $state("");
  let fetched = $state<RegistryFetch | null>(null);
  let approveNetwork = $state(false);
  let cacheDir = $state("~/.cache/scarlix-studio/registry");
  let installRoot = $state("~/.local/share/scarlix-studio/packages");
  let plan = $state<RegistryInstallPlan | null>(null);
  let approveOverwrite = $state(false);
  let acknowledge = $state(false);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");

  let newId = $state("");
  let newName = $state("");
  let newLocation = $state("");
  let newChannel = $state<"stable" | "beta" | "rolling">("stable");
  let newRequireSignature = $state(false);
  let newSigningKeyEnv = $state("");

  const selected = $derived(
    sources.find((s) => s.id === selectedId) ?? sources[0] ?? null,
  );
  const needsAck = $derived(
    plan !== null && plan.trustAssessment.hasCode && plan.entry.trust === "native",
  );

  // Changing plan inputs invalidates the plan and its approvals
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void installRoot;
    void cacheDir;
    void selectedId;
    untrack(() => {
      if (plan) {
        plan = null;
        approveOverwrite = false;
        acknowledge = false;
      }
    });
  });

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

  function loadSources() {
    if (!inDesktopShell) return;
    void run(async () => {
      sources = await registrySourcesList(sourcesPath);
      if (!sources.some((s) => s.id === selectedId)) {
        selectedId = sources[0]?.id ?? "";
      }
    });
  }

  onMount(loadSources);

  function addSource() {
    void run(async () => {
      sources = await registrySourceAdd(sourcesPath, {
        id: newId.trim(),
        name: newName.trim(),
        location: newLocation.trim(),
        channel: newChannel,
        requireSignature: newRequireSignature,
        signingKeyEnv: newSigningKeyEnv.trim() || null,
      });
      selectedId = newId.trim();
      fetched = null;
      plan = null;
      newId = "";
      newName = "";
      newLocation = "";
      newSigningKeyEnv = "";
      newRequireSignature = false;
    });
  }

  function removeSource(id: string) {
    void run(async () => {
      sources = await registrySourceRemove(sourcesPath, id);
      if (selectedId === id) selectedId = sources[0]?.id ?? "";
      fetched = null;
      plan = null;
    });
  }

  function fetchIndex() {
    if (!selected) return;
    const source = selected;
    void run(async () => {
      fetched = await registryFetch(source, approveNetwork);
      plan = null;
      notice = $t("registry.fetched", {
        name: fetched.indexName,
        count: fetched.entries.length,
      });
    });
  }

  function planInstall(view: RegistryEntryView) {
    if (!selected) return;
    const source = selected;
    void run(async () => {
      plan = await registryInstallPlan(
        source,
        view.entry.id,
        view.entry.version,
        cacheDir,
        installRoot,
        approveNetwork,
      );
      approveOverwrite = false;
      acknowledge = false;
    });
  }

  function applyInstall() {
    if (!plan) return;
    const current = plan;
    void run(async () => {
      const report = await registryInstallApply(
        current,
        approveOverwrite,
        acknowledge,
      );
      notice = $t("registry.installed", { path: report.installDir });
      plan = null;
    });
  }
</script>

<section aria-labelledby="registry-heading">
  <h2 id="registry-heading">{$t("registry.heading")}</h2>
  <p class="muted">{$t("registry.intro")}</p>
  {#if error}
    <p class="status-error" role="alert">{error}</p>
  {/if}
  {#if notice}
    <p class="status-ok" aria-live="polite">{notice}</p>
  {/if}

  <label>
    {$t("registry.sourcesFile")}
    <input bind:value={sourcesPath} autocomplete="off" disabled={!inDesktopShell} />
  </label>

  {#if sources.length === 0}
    <p class="muted">{$t("registry.noSources")}</p>
  {:else}
    <ul class="checklist">
      {#each sources as source (source.id)}
        <li>
          <label>
            <input
              type="radio"
              name="registry-source"
              value={source.id}
              bind:group={selectedId}
            />
            {source.name} <code>{source.id}</code> · {source.channel} ·
            <code>{source.location}</code>
          </label>
          <button
            type="button"
            disabled={busy || !inDesktopShell}
            onclick={() => removeSource(source.id)}
          >
            {$t("registry.removeSource")}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <form
    onsubmit={(e) => {
      e.preventDefault();
      addSource();
    }}
  >
    <h3>{$t("registry.addSource")}</h3>
    <label>
      {$t("registry.sourceId")}
      <input bind:value={newId} required autocomplete="off" placeholder="org.example.registry" />
    </label>
    <label>
      {$t("registry.sourceName")}
      <input bind:value={newName} required autocomplete="off" />
    </label>
    <label>
      {$t("registry.location")}
      <input bind:value={newLocation} required autocomplete="off" />
    </label>
    <label>
      {$t("registry.channel")}
      <select bind:value={newChannel}>
        <option value="stable">stable</option>
        <option value="beta">beta</option>
        <option value="rolling">rolling</option>
      </select>
    </label>
    <label>
      {$t("registry.signingKeyEnv")}
      <input bind:value={newSigningKeyEnv} autocomplete="off" placeholder="SCARLIX_PACKAGE_SIGNING_KEY" />
    </label>
    <label class="approve">
      <input type="checkbox" bind:checked={newRequireSignature} />
      {$t("registry.requireSignature")}
    </label>
    <button type="submit" disabled={busy || !inDesktopShell}>
      {$t("registry.addSource")}
    </button>
  </form>

  <label class="approve">
    <input type="checkbox" bind:checked={approveNetwork} />
    {$t("registry.approveNetwork")}
  </label>
  <button
    type="button"
    disabled={busy || !inDesktopShell || !selected}
    onclick={fetchIndex}
  >
    {$t("registry.fetch")}
  </button>

  {#if fetched}
    <p>
      {$t("registry.indexSignature", { status: fetched.signatureStatus.status })}
      — {fetched.signatureStatus.detail}
    </p>
    {#each fetched.warnings as warning (warning)}
      <p class="status-warning" role="note">{warning}</p>
    {/each}
    <ul class="checklist">
      {#each fetched.entries as view (view.entry.id + view.entry.version + view.entry.channel)}
        <li>
          <strong>{view.entry.name}</strong> {view.entry.version}
          <code>{view.entry.id}</code>
          <div class="muted">
            {$t("registry.entryMeta", {
              kind: view.entry.kind,
              channel: view.entry.channel,
              trust: view.entry.trust,
              license: view.entry.license,
              author: view.entry.author,
            })}
          </div>
          {#if view.entry.description}
            <div>{view.entry.description}</div>
          {/if}
          <div class="muted">
            {$t("registry.signature", { status: view.signatureStatus.status })}
          </div>
          {#each view.warnings as warning (warning)}
            <p class="status-warning" role="note">{warning}</p>
          {/each}
          <button
            type="button"
            disabled={busy || !inDesktopShell || !view.installable}
            onclick={() => planInstall(view)}
          >
            {$t("registry.planInstall")}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <label>
    {$t("registry.cacheDir")}
    <input bind:value={cacheDir} autocomplete="off" disabled={!inDesktopShell} />
  </label>
  <label>
    {$t("registry.installRoot")}
    <input bind:value={installRoot} autocomplete="off" disabled={!inDesktopShell} />
  </label>

  {#if plan}
    <h3>
      {$t("registry.installPlanFor", {
        name: plan.entry.name,
        version: plan.entry.version,
      })}
    </h3>
    <p>
      {$t("registry.planSummary", {
        path: plan.installPlan.installDir,
        count: plan.installPlan.files.length,
      })}
    </p>
    {#each plan.warnings ?? [] as warning (warning)}
      <p class="status-warning" role="note">{warning}</p>
    {/each}
    {#if plan.installPlan.needsOverwriteApproval}
      <label class="approve">
        <input type="checkbox" bind:checked={approveOverwrite} />
        {$t("registry.approveOverwrite")}
      </label>
    {/if}
    {#if needsAck}
      <label class="approve">
        <input type="checkbox" bind:checked={acknowledge} />
        {$t("registry.acknowledge")}
      </label>
    {/if}
    <button
      type="button"
      disabled={busy ||
        !inDesktopShell ||
        (plan.installPlan.needsOverwriteApproval && !approveOverwrite) ||
        (needsAck && !acknowledge)}
      onclick={applyInstall}
    >
      {$t("registry.applyInstall")}
    </button>
  {/if}
</section>
