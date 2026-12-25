<script lang="ts">
  import { onMount } from "svelte";
  import { modeEnter, modeLeave, modeList, modePlan } from "./api";
  import type {
    CommandError,
    ModeListView,
    ModePlanView,
    ModeProfile,
    ModeReport,
    ProcessAction,
  } from "./types";

  interface Props {
    inDesktopShell: boolean;
  }
  let { inDesktopShell }: Props = $props();

  // Desktop modes (Milestone M1). Freeze is reversible, stop is not;
  // both are explicit, exact-PID only, and built-in modes touch no
  // processes at all. Entering writes only Studio's overlay file.
  let view = $state<ModeListView | null>(null);
  let selectedId = $state("gaming");
  let planView = $state<ModePlanView | null>(null);
  let report = $state<ModeReport | null>(null);
  let confirmedEnter = $state(false);
  let busy = $state(false);
  let error = $state("");
  let actionLabel = $state("");
  let actionPid = $state("");
  let actionKind = $state<"freeze" | "stop">("freeze");
  let customActions = $state<ProcessAction[]>([]);
  let confirmedStops = $state<number[]>([]);

  const selected = $derived(
    view?.modes.find((m) => m.id === selectedId) ?? null,
  );
  const draft = $derived<ModeProfile | null>(
    selected
      ? { ...selected, processActions: customActions }
      : null,
  );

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
      view = await modeList();
      await refreshPlan();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function refreshPlan() {
    if (!draft) return;
    planView = await modePlan(draft);
  }

  async function select(id: string) {
    selectedId = id;
    confirmedEnter = false;
    report = null;
    await refreshPlan().catch((e) => (error = errorMessage(e)));
  }

  function addAction() {
    const pid = Number(actionPid);
    if (!actionLabel.trim() || !Number.isInteger(pid) || pid <= 1) {
      error = "Give the process a label and its exact PID (> 1).";
      return;
    }
    customActions = [
      ...customActions,
      {
        label: actionLabel.trim(),
        pid,
        action: actionKind,
        confirmed: actionKind === "stop",
      },
    ];
    actionLabel = "";
    actionPid = "";
    error = "";
    void refreshPlan().catch((e) => (error = errorMessage(e)));
  }

  function removeAction(pid: number) {
    customActions = customActions.filter((a) => a.pid !== pid);
    confirmedStops = confirmedStops.filter((p) => p !== pid);
    void refreshPlan().catch((e) => (error = errorMessage(e)));
  }

  async function enter() {
    if (!draft) return;
    busy = true;
    error = "";
    try {
      report = await modeEnter(draft, {
        dryRun: false,
        confirmedEnter,
        confirmedStopPids: confirmedStops,
      });
      view = await modeList();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function leave() {
    busy = true;
    error = "";
    try {
      report = await modeLeave();
      view = await modeList();
      await refreshPlan();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  onMount(load);
</script>

<section aria-labelledby="modes-heading">
  <h2 id="modes-heading">Desktop Modes</h2>
  <p class="muted">
    Gaming, Focus and Presentation profiles. Entering a mode writes only
    Studio's overlay file (your main config is never edited) and freezes —
    never stops — only the exact processes you add yourself.
  </p>

  {#if !inDesktopShell}
    <p class="muted">Open in the desktop shell to use desktop modes.</p>
  {:else if view}
    <div class="cards" role="group" aria-label="Desktop modes">
      {#each view.modes as mode}
        <button
          type="button"
          class={["card", { selected: mode.id === selectedId }]}
          aria-pressed={mode.id === selectedId}
          onclick={() => select(mode.id)}
        >
          <strong>{mode.name}</strong>
          {#if view.activeModeId === mode.id}<span class="pill">active</span>{/if}
          <span class="muted">{mode.description}</span>
          <span class="effects">
            animations {mode.effects.animations === undefined
              ? "unchanged"
              : mode.effects.animations
                ? "on"
                : "off"} · gaps {mode.effects.gaps ?? "unchanged"} ·
            notifications {mode.effects.notifications} · shell {mode.effects.shell}
          </span>
        </button>
      {/each}
    </div>

    <details class="setup">
      <summary>One-time overlay setup</summary>
      <p>
        Add this line at the end of <code>~/.config/niri/config.kdl</code> once.
        Studio then writes only <code>{view.overlayPath}</code>; emptying it
        (leaving the mode) returns you to your own config, live-reloaded.
      </p>
      <pre>{view.overlayIncludeLine}</pre>
    </details>

    <fieldset>
      <legend>Process actions (optional, exact PID only)</legend>
      <p class="muted">
        <strong>Freeze</strong> pauses a process and resumes it exactly where it
        was when the mode ends — nothing is lost. <strong>Stop</strong> asks it
        to exit; unsaved state may be lost and Studio cannot restart it.
        Nothing is ever killed by name.
      </p>
      {#each customActions as action}
        <p>
          {action.action} <strong>{action.label}</strong> (pid {action.pid})
          {#if action.action === "stop"}
            <label>
              <input
                type="checkbox"
                checked={confirmedStops.includes(action.pid)}
                onchange={(e) => {
                  const checked = (e.currentTarget as HTMLInputElement).checked;
                  confirmedStops = checked
                    ? [...confirmedStops, action.pid]
                    : confirmedStops.filter((p) => p !== action.pid);
                }}
              />
              I explicitly confirm stopping it
            </label>
          {/if}
          <button type="button" onclick={() => removeAction(action.pid)}>
            Remove
          </button>
        </p>
      {/each}
      <div class="add">
        <input placeholder="Label (e.g. browser)" bind:value={actionLabel} />
        <input placeholder="Exact PID" inputmode="numeric" bind:value={actionPid} />
        <select bind:value={actionKind} aria-label="Action kind">
          <option value="freeze">Freeze (reversible)</option>
          <option value="stop">Stop (may lose state)</option>
        </select>
        <button type="button" onclick={addAction}>Add</button>
      </div>
    </fieldset>

    {#if planView}
      <h3>Plan</h3>
      {#if planView.plan.blockers.length}
        <ul class="error">
          {#each planView.plan.blockers as blocker}<li>{blocker}</li>{/each}
        </ul>
      {/if}
      <ol>
        {#each planView.plan.steps as step}
          <li>
            {step.description}
            {#if step.binding === "unknown"}<em>(unknown binding — not executed)</em>{/if}
          </li>
        {/each}
      </ol>
      {#each planView.plan.warnings as warning}
        <p class="muted">{warning}</p>
      {/each}
      <details>
        <summary>Overlay file preview</summary>
        <pre>{planView.overlayKdl}</pre>
      </details>
      <p class="muted">
        Leaving the mode reverses this: thaw frozen processes, empty the
        overlay, clear state.
      </p>
    {/if}

    <label>
      <input type="checkbox" bind:checked={confirmedEnter} />
      I confirm entering {selected?.name} mode
    </label>
    <div class="actions">
      <button
        type="button"
        disabled={busy || !confirmedEnter || (planView?.plan.blockers.length ?? 1) > 0}
        onclick={enter}
      >
        Enter {selected?.name}
      </button>
      <button type="button" disabled={busy || !view.activeModeId} onclick={leave}>
        Leave mode (clean teardown)
      </button>
    </div>

    {#if report}
      <p role="status">
        Executed: {report.executed.join(", ") || "nothing"}
        {#if report.skippedUnknown.length}
          · skipped (unknown binding): {report.skippedUnknown.join(", ")}
        {/if}
        {#if report.failures.length}
          · failures: {report.failures.join("; ")}
        {/if}
      </p>
    {/if}
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>

<style>
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(15rem, 1fr));
    gap: 1rem;
    margin: 1rem 0;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    text-align: left;
    padding: 1rem;
    border-radius: var(--studio-radius, 16px);
    border: 1px solid var(--studio-border);
    background: var(--studio-surface);
    color: var(--studio-text);
    cursor: pointer;
    font: inherit;
  }
  .card.selected {
    border-color: var(--studio-primary);
    box-shadow: 0 0 0 1px var(--studio-primary);
  }
  .pill {
    align-self: flex-start;
    border: 1px solid var(--studio-success);
    color: var(--studio-success);
    border-radius: 999px;
    padding: 0.05rem 0.55rem;
    font-size: 0.75rem;
  }
  .effects {
    font-size: 0.85rem;
    color: var(--studio-text-muted);
  }
  .add {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .actions {
    display: flex;
    gap: 0.75rem;
    margin-top: 0.75rem;
  }
  pre {
    overflow: auto;
    padding: 0.8rem;
    border: 1px solid var(--studio-border);
    border-radius: 10px;
  }
  .error {
    color: var(--studio-danger);
  }
</style>
