<script lang="ts">
  import { t } from "./i18n";
  import { onMount } from "svelte";
  import {
    profileSampleCompose,
    shellExecuteSwitch,
    shellList,
    shellPlanSwitch,
    shellSupportMatrix,
  } from "./api";
  import type {
    CommandError,
    ProfileSampleView,
    ShellListEntry,
    SupportMatrix,
    SwitchPlan,
    SwitchReport,
    ThemeTokens,
  } from "./types";
  import {
    canExecuteSwitch,
    planNeedsStopConfirmation,
    targetPreviewVars,
    verifiedActionCount,
  } from "./shellLogic.js";

  interface Props {
    tokens: ThemeTokens | null;
    inDesktopShell: boolean;
  }
  let { tokens, inDesktopShell }: Props = $props();

  let shells = $state<ShellListEntry[]>([]);
  let selectedId = $state("");
  let plan = $state<SwitchPlan | null>(null);
  let report = $state<SwitchReport | null>(null);
  let matrix = $state<SupportMatrix | null>(null);
  let profile = $state<ProfileSampleView | null>(null);
  let confirmedStop = $state(false);
  let busy = $state(false);
  let error = $state("");

  const selected = $derived(
    shells.find((s) => s.descriptor.id === selectedId) ?? null,
  );
  const current = $derived(shells.find((s) => s.recordedRunning) ?? null);
  const previewVars = $derived(targetPreviewVars(tokens));
  const previewStyle = $derived(
    Object.entries(previewVars)
      .map(([key, value]) => `${key}: ${value}`)
      .join("; "),
  );
  const executable = $derived(canExecuteSwitch(plan, confirmedStop));

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") return err.message;
    return String(e);
  }

  async function load() {
    if (!inDesktopShell) return;
    busy = true;
    error = "";
    try {
      shells = await shellList();
      matrix = await shellSupportMatrix();
      profile = await profileSampleCompose();
      const first =
        shells.find((s) => !s.recordedRunning) ?? shells[0] ?? null;
      if (first) await select(first.descriptor.id);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function select(id: string) {
    selectedId = id;
    confirmedStop = false;
    report = null;
    plan = null;
    try {
      plan = await shellPlanSwitch(id);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function dryRun() {
    if (!selected) return;
    busy = true;
    error = "";
    try {
      report = await shellExecuteSwitch(selected.descriptor.id, {
        dryRun: true,
        confirmedStopCurrent: false,
        acceptUnknownReadiness: false,
      });
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function execute() {
    if (!selected || !executable) return;
    busy = true;
    error = "";
    try {
      report = await shellExecuteSwitch(selected.descriptor.id, {
        dryRun: false,
        confirmedStopCurrent: confirmedStop,
        acceptUnknownReadiness: false,
      });
      shells = await shellList();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  onMount(load);
</script>

<section aria-labelledby="shell-studio-heading" class="shell-studio">
  <h2 id="shell-studio-heading">{$t("shell.title")}</h2>
  <p class="muted">
    {$t("shell.intro")}
  </p>

  {#if !inDesktopShell}
    <p class="muted">{$t("common.backendUnavailablePreview")}</p>
  {:else if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class="picker" role="listbox" aria-label={$t("shell.targetShell")}>
    {#each shells as entry (entry.descriptor.id)}
      <button
        type="button"
        class={entry.descriptor.id === selectedId
          ? "shell-card selected"
          : "shell-card"}
        aria-pressed={entry.descriptor.id === selectedId}
        onclick={() => select(entry.descriptor.id)}
      >
        <span class="shell-name">{entry.descriptor.name}</span>
        <span class="shell-meta">
          {entry.descriptor.runtime} · {entry.descriptor.compositors.join(", ")}
        </span>
        <span class="shell-meta">
          {entry.installed ? $t("common.installed") : $t("common.notInstalled")} ·
          {$t(`shell.support.${["tested", "untested", "not-installed"].includes(entry.supportStatus) ? entry.supportStatus : "unknown"}`)}
          {#if entry.recordedRunning}{$t("shell.runningRecorded")}{/if}
        </span>
        <span class="shell-meta">
          {$t("shell.verifiedActions", { count: verifiedActionCount(entry.descriptor) })}
        </span>
      </button>
    {/each}
  </div>

  {#if selected}
    <div class="split" style={previewStyle}>
      <div class="split-pane">
        <h3>{$t("shell.now")}</h3>
        <p class="split-shell">{current?.descriptor.name ?? $t("shell.noShellRecorded")}</p>
        <p class="muted">
          {current
            ? $t("shell.startedByStudio")
            : $t("shell.notStartedByStudio")}
        </p>
      </div>
      <div class="split-pane target">
        <h3>{$t("shell.targetPreview")}</h3>
        <p class="split-shell">{selected.descriptor.name}</p>
        <div class="preview-bar" aria-hidden="true">
          <span class="preview-dot"></span>
          <span class="preview-pill"></span>
          <span class="preview-pill short"></span>
        </div>
        <p class="muted">{selected.descriptor.notes}</p>
        {#if selected.warning}<p class="warning">{selected.warning}</p>{/if}
      </div>
    </div>
  {/if}

  {#if plan}
    <h3>{$t("shell.dryRunPlan")}</h3>
    <ol class="steps">
      {#each plan.steps as step (step.kind)}
        <li>
          <strong>{step.kind}</strong> — {step.description}
          {#if step.argv.length}<code>{step.argv.join(" ")}</code>{/if}
          {#if step.requiresConfirmation}
            <span class="badge">{$t("shell.needsConfirmation")}</span>
          {/if}
        </li>
      {/each}
    </ol>
    {#each plan.warnings as warning (warning)}
      <p class="warning">{warning}</p>
    {/each}
    {#each plan.blockers as blocker (blocker)}
      <p class="error" role="alert">{blocker}</p>
    {/each}

    {#if planNeedsStopConfirmation(plan)}
      <label class="guard">
        <input type="checkbox" bind:checked={confirmedStop} />
        {$t("shell.confirmStop", {
          name: current?.descriptor.name ?? $t("shell.recordedShell"),
        })}
      </label>
    {/if}

    <div class="actions">
      <button type="button" class="big secondary" disabled={busy} onclick={dryRun}>
        {$t("shell.dryRun")}
      </button>
      <button
        type="button"
        class="big primary"
        disabled={busy || !executable}
        onclick={execute}
      >
        {$t("shell.switchTo", { name: selected?.descriptor.name ?? "" })}
      </button>
    </div>
  {/if}

  {#if report}
    <div class="report" role="status">
      <h3>{$t("shell.result", { outcome: report.outcome })}</h3>
      {#if report.executed.length}
        <p>{$t("shell.executed", { steps: report.executed.join(" → ") })}</p>
      {/if}
      {#each report.notes as note (note)}<p class="muted">{note}</p>{/each}
    </div>
  {/if}

  {#if matrix}
    <h3>{$t("shell.supportMatrix")}</h3>
    <div class="matrix-wrap">
      <table class="matrix">
        <thead>
          <tr>
            <th>{$t("shell.capability")}</th>
            {#each matrix.adapterIds as id (id)}<th>{id}</th>{/each}
          </tr>
        </thead>
        <tbody>
          {#each matrix.rows as row (row.capabilityId)}
            <tr>
              <td><code>{row.capabilityId}</code></td>
              {#each row.cells as cell (cell.adapterId)}
                <td class="status-{cell.status}" title={cell.note ?? ""}>
                  {cell.status}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}

  {#if profile}
    <h3>{$t("shell.profileComposition", { name: profile.bundleName })}</h3>
    <p class="muted">
      {$t("shell.layersIntro")}
    </p>
    <div class="domains">
      {#each Object.entries(profile.composed.domains) as [domain, values] (domain)}
        <div class="domain">
          <h4>{domain}</h4>
          {#each Object.entries(values) as [key, value] (key)}
            <p>
              <code>{key}</code> = {JSON.stringify(value)}
              <span class="muted">
                ({profile.composed.provenance[`${domain}.${key}`]?.layerId})
              </span>
            </p>
          {/each}
        </div>
      {/each}
    </div>
    <h4>{$t("shell.keybinds")}</h4>
    <ul class="keybinds">
      {#each profile.keybinds.effective as bind (bind.chord)}
        <li>
          <code>{bind.chord}</code> → {bind.action}
          <span class="badge">{bind.origin}</span>
        </li>
      {/each}
    </ul>
    {#each profile.keybinds.preservedUserChords as chord (chord)}
      <p class="warning">
        {$t("shell.bindPreserved", { chord })}
      </p>
    {/each}
  {/if}
</section>

<style>
  .shell-studio { display: flex; flex-direction: column; gap: 1rem; }
  .picker {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(16rem, 100%), 1fr));
    gap: 1rem;
  }
  .shell-card {
    display: flex; flex-direction: column; align-items: flex-start;
    gap: 0.35rem; text-align: left; cursor: pointer;
    padding: 1.25rem; border-radius: var(--studio-radius);
    border: 2px solid var(--studio-border);
    background: var(--studio-surface); color: var(--studio-text);
    font: inherit;
  }
  .shell-card.selected {
    border-color: var(--studio-primary);
    box-shadow: 0 8px 28px color-mix(in srgb, var(--studio-primary) 30%, transparent);
  }
  .shell-name { font-size: 1.5rem; font-weight: 650; }
  .shell-meta { color: var(--studio-text-secondary); font-size: 0.92rem; }
  .split {
    display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 0;
    border-radius: var(--studio-radius); overflow: hidden;
    border: 1px solid var(--studio-border);
  }
  .split-pane { padding: 1.25rem; background: var(--studio-surface); }
  .split-pane.target {
    background: var(--shell-preview-background);
    color: var(--shell-preview-text);
    border-left: 2px solid var(--shell-preview-primary);
  }
  .split-pane.target .muted { color: var(--shell-preview-muted); }
  .split-shell { font-size: 1.35rem; font-weight: 650; margin: 0.25rem 0; }
  .preview-bar {
    display: flex; align-items: center; gap: 0.6rem;
    padding: 0.6rem 0.9rem; border-radius: 999px;
    background: var(--shell-preview-surface);
    border: 1px solid var(--shell-preview-border);
  }
  .preview-dot {
    width: 0.9rem; height: 0.9rem; border-radius: 50%;
    background: var(--shell-preview-primary);
  }
  .preview-pill {
    height: 0.7rem; width: 5rem; border-radius: 999px;
    background: var(--shell-preview-elevated);
  }
  .preview-pill.short { width: 2.5rem; }
  .steps li { margin: 0.4rem 0; }
  .steps code, .keybinds code, .domain code { font-size: 0.9em; }
  .badge {
    border: 1px solid var(--studio-border); border-radius: 999px;
    padding: 0.1rem 0.55rem; font-size: 0.9rem;
    color: var(--studio-text-secondary);
  }
  .guard {
    display: flex; gap: 0.75rem; align-items: center;
    font-size: 1.05rem; padding: 1rem;
    border: 1px solid var(--studio-warning);
    border-radius: var(--studio-radius-medium);
  }
  .guard input { width: 1.4rem; height: 1.4rem; }
  .actions { display: flex; gap: 1rem; flex-wrap: wrap; }
  .big {
    font: inherit; font-size: 1.1rem; font-weight: 600;
    padding: 0.9rem 1.8rem; border-radius: 999px; cursor: pointer;
    border: 1px solid var(--studio-border);
  }
  .big.primary {
    background: var(--studio-primary); color: var(--studio-background);
    border-color: transparent;
  }
  .big.secondary { background: var(--studio-surface); color: var(--studio-text); }
  .big:disabled { opacity: 0.45; cursor: not-allowed; }
  .warning { color: var(--studio-warning); }
  .error { color: var(--studio-danger); }
  .matrix-wrap { overflow-x: auto; }
  .matrix { border-collapse: collapse; width: 100%; font-size: 0.9rem; }
  .matrix th, .matrix td {
    border: 1px solid var(--studio-border);
    padding: 0.4rem 0.6rem; text-align: left;
  }
  .status-native { color: var(--studio-success); }
  .status-adapted { color: var(--studio-secondary); }
  .status-partial { color: var(--studio-warning); }
  .status-unknown { color: var(--studio-text-secondary); }
  .status-unsupported { color: var(--studio-danger); }
  .domains {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(14rem, 100%), 1fr));
    gap: 1rem;
  }
  .domain {
    padding: 1rem; border-radius: var(--studio-radius-medium);
    border: 1px solid var(--studio-border);
    background: var(--studio-surface);
  }
  @media (max-width: 720px) {
    .split { grid-template-columns: minmax(0, 1fr); }
  }
</style>
