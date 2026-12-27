<script lang="ts">
  import { t } from "./i18n";
  import { onMount } from "svelte";
  import {
    diagnosticsDoctor,
    diagnosticsExplain,
    diagnosticsTimings,
    livePreviewPublish,
    livePreviewRevert,
    livePreviewStatus,
    wasmRunPlugin,
    wasmTestPlugin,
  } from "./api";
  import type {
    CommandError,
    DoctorDiagnostics,
    ExplainEntry,
    LivePreviewStatus,
    ThemeTokens,
    TimingEntry,
    WasmRunReport,
  } from "./types";

  interface Props {
    tokens: ThemeTokens | null;
    inDesktopShell: boolean;
  }
  let { tokens, inDesktopShell }: Props = $props();

  // Diagnostics, live preview and WASM sandbox (Starship/Mandara
  // inspired). Everything here mirrors the CLI; live preview only
  // writes the preview channel, never live target configuration.
  let doctor = $state<DoctorDiagnostics | null>(null);
  let timings = $state<TimingEntry[]>([]);
  let explainEntries = $state<ExplainEntry[]>([]);
  let preview = $state<LivePreviewStatus | null>(null);
  let wasmReport = $state<WasmRunReport | null>(null);
  let wasmPath = $state("~/plugins/my-plugin.wasm");
  let grantMetrics = $state(false);
  let busy = $state(false);
  let error = $state("");

  function errorMessage(e: unknown): string {
    const err = e as Partial<CommandError>;
    return err && typeof err.message === "string" ? err.message : String(e);
  }

  async function run(work: () => Promise<void>) {
    busy = true;
    error = "";
    try {
      await work();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (inDesktopShell) {
      livePreviewStatus()
        .then((status) => (preview = status))
        .catch(() => {});
    }
  });
</script>

<section aria-labelledby="tools-heading">
  <h2 id="tools-heading">{$t("tools.title")}</h2>
  <p class="muted">{$t("tools.intro")}</p>
  {#if error}<p class="status-error" role="alert">{error}</p>{/if}

  <div class="tools-row">
    <button type="button" disabled={busy || !inDesktopShell}
      onclick={() => run(async () => { doctor = await diagnosticsDoctor(null); })}>
      {$t("tools.doctor")}
    </button>
    <button type="button" disabled={busy || !inDesktopShell}
      onclick={() => run(async () => { timings = await diagnosticsTimings(); })}>
      {$t("tools.timings")}
    </button>
    <button type="button" disabled={busy || !inDesktopShell}
      onclick={() => run(async () => { explainEntries = await diagnosticsExplain(null); })}>
      {$t("tools.explain")}
    </button>
  </div>

  {#if doctor}
    <ul>
      {#each doctor.findings as finding (finding.id)}
        <li>[{finding.status}] {finding.id}: {finding.detail}</li>
      {/each}
    </ul>
  {/if}
  {#if timings.length}
    <ul>
      {#each timings as entry (entry.id)}
        <li>{entry.averageMicros} µs — {entry.label} ({entry.iterations}×)</li>
      {/each}
    </ul>
  {/if}
  {#if explainEntries.length}
    <ul>
      {#each explainEntries as entry (entry.id)}
        <li><strong>{entry.title}</strong> — {entry.summary}</li>
      {/each}
    </ul>
  {/if}

  <h3>{$t("tools.livePublish")}</h3>
  {#if preview}
    <p>
      {$t("tools.liveStatus", {
        state: $t(preview.active ? "tools.liveActive" : "tools.liveInactive"),
        revision: preview.revision ?? "—",
        channel: preview.channelDir,
      })}
    </p>
  {/if}
  {#if !tokens}<p class="muted">{$t("tools.noTokens")}</p>{/if}
  <div class="tools-row">
    <button type="button" disabled={busy || !inDesktopShell || !tokens}
      onclick={() =>
        run(async () => {
          if (tokens) preview = await livePreviewPublish(tokens, null, "Studio draft");
        })}>
      {$t("tools.livePublish")}
    </button>
    <button type="button" disabled={busy || !inDesktopShell}
      onclick={() => run(async () => { preview = await livePreviewRevert(); })}>
      {$t("tools.liveRevert")}
    </button>
  </div>

  <h3>WASM sandbox</h3>
  <div class="tools-row">
    <button type="button" disabled={busy || !inDesktopShell}
      onclick={() => run(async () => { wasmReport = await wasmTestPlugin(); })}>
      {$t("tools.wasmTest")}
    </button>
  </div>
  <label>
    {$t("tools.wasmPath")}
    <input bind:value={wasmPath} autocomplete="off" />
  </label>
  <label>
    <input type="checkbox" bind:checked={grantMetrics} />
    {$t("tools.wasmMetrics")}
  </label>
  <button type="button" disabled={busy || !inDesktopShell}
    onclick={() =>
      run(
        async () => {
          wasmReport = await wasmRunPlugin(
            wasmPath,
            grantMetrics ? ["system.metrics.read"] : [],
          );
        },
      )}>
    {$t("tools.wasmRun")}
  </button>
  {#if wasmReport}
    <p>
      {$t("tools.result", {
        result: wasmReport.result,
        used: wasmReport.fuelConsumed,
        limit: wasmReport.fuelLimit,
        log: wasmReport.logCodes.join(", ") || "—",
      })}
    </p>
  {/if}
</section>

<style>
  .tools-row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin: 0.5rem 0;
  }
</style>
