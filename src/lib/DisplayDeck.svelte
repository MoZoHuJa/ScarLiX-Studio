<script lang="ts">
  import { onMount } from "svelte";
  import { safeNumber } from "./cssSafe";
  import { displayPlan, displaySample } from "./api";
  import type {
    CommandError,
    DisplayPlanView,
    DisplayProfile,
    OutputConfig,
  } from "./types";
  import {
    collisions,
    fitTransform,
    logicalSize,
    modeLabel,
    refreshLabel,
    snapPosition,
  } from "./displayLogic.js";

  interface Props {
    inDesktopShell: boolean;
  }
  let { inDesktopShell }: Props = $props();

  // Display Deck (Milestone M5). Canvas + per-output panel in the
  // warm-dark reference style. This edits a profile and produces a
  // validated plan + persistent KDL export; it never changes real
  // displays from here. Risky changes show the auto-revert guard
  // that would protect a real apply.
  let current = $state<DisplayProfile | null>(null);
  let draft = $state<DisplayProfile | null>(null);
  let selectedName = $state("");
  let plan = $state<DisplayPlanView | null>(null);
  let identify = $state(false);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");
  let revertCountdown = $state<number | null>(null);
  let revertTimer: ReturnType<typeof setInterval> | null = null;

  const selected = $derived(
    draft?.outputs.find((o) => o.name === selectedName) ?? null,
  );
  const activeCount = $derived(
    draft?.outputs.filter((o) => o.enabled).length ?? 0,
  );
  const overlap = $derived(draft ? collisions(draft.outputs) : []);
  const transform = $derived(
    draft ? fitTransform(draft.outputs, 760, 500) : null,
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
      const sample = await displaySample();
      current = sample;
      draft = JSON.parse(JSON.stringify(sample)) as DisplayProfile;
      selectedName = sample.outputs[0]?.name ?? "";
      await refreshPlan();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function refreshPlan() {
    if (!current || !draft) return;
    plan = await displayPlan(current, draft);
  }

  function updateSelected(patch: Partial<OutputConfig>) {
    if (!draft || !selected) return;
    draft = {
      ...draft,
      outputs: draft.outputs.map((o) =>
        o.name === selected.name ? { ...o, ...patch } : o,
      ),
    };
    void refreshPlan().catch((e) => (error = errorMessage(e)));
  }

  function setMode(index: number) {
    if (!selected) return;
    const modes = selected.availableModes ?? [selected.mode];
    const mode = modes[index];
    if (mode) updateSelected({ mode });
  }

  // Dragging on the canvas: pointer position -> logical coordinates,
  // snapped to neighbours. Collisions highlight live.
  let drag: { name: string; dx: number; dy: number } | null = null;
  function onPointerDown(event: PointerEvent, output: OutputConfig) {
    if (!transform) return;
    selectedName = output.name;
    const rectEl = (event.currentTarget as HTMLElement).getBoundingClientRect();
    drag = {
      name: output.name,
      dx: (event.clientX - rectEl.left) / transform.scale,
      dy: (event.clientY - rectEl.top) / transform.scale,
    };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }
  function onPointerMove(event: PointerEvent) {
    if (!drag || !draft || !transform) return;
    const canvas = (event.currentTarget as HTMLElement).parentElement;
    if (!canvas) return;
    const box = canvas.getBoundingClientRect();
    const moving = draft.outputs.find((o) => o.name === drag?.name);
    if (!moving) return;
    const rawX = (event.clientX - box.left - transform.offsetX) / transform.scale - drag.dx;
    const rawY = (event.clientY - box.top - transform.offsetY) / transform.scale - drag.dy;
    const snapped = snapPosition(
      moving,
      Math.round(rawX),
      Math.round(rawY),
      draft.outputs,
      24,
    );
    draft = {
      ...draft,
      outputs: draft.outputs.map((o) =>
        o.name === moving.name ? { ...o, x: snapped.x, y: snapped.y } : o,
      ),
    };
  }
  function onPointerUp() {
    if (!drag) return;
    drag = null;
    void refreshPlan().catch((e) => (error = errorMessage(e)));
  }

  function center() {
    if (!draft) return;
    const enabled = draft.outputs.filter((o) => o.enabled);
    if (!enabled.length) return;
    const minX = Math.min(...enabled.map((o) => o.x));
    const minY = Math.min(...enabled.map((o) => o.y));
    draft = {
      ...draft,
      outputs: draft.outputs.map((o) => ({
        ...o,
        x: o.x - minX,
        y: o.y - minY,
      })),
    };
    void refreshPlan().catch((e) => (error = errorMessage(e)));
  }

  function reset() {
    if (!current) return;
    draft = JSON.parse(JSON.stringify(current)) as DisplayProfile;
    notice = "";
    stopRevert();
    void refreshPlan().catch((e) => (error = errorMessage(e)));
  }

  function stopRevert() {
    if (revertTimer) clearInterval(revertTimer);
    revertTimer = null;
    revertCountdown = null;
  }

  // APPLY here produces the validated plan/export and demonstrates
  // the auto-revert guard. It does not change real displays: live
  // discovery/apply on hardware is unverified (see feature status).
  function apply() {
    if (!plan?.valid) return;
    if (plan.needsAutoRevert) {
      revertCountdown = 15;
      notice =
        "Risky change: on a real apply the previous profile would be restored automatically unless you confirm within 15 s.";
      stopRevertTimerOnly();
      revertTimer = setInterval(() => {
        if (revertCountdown === null) return;
        revertCountdown -= 1;
        if (revertCountdown <= 0) {
          stopRevert();
          reset();
          notice = "Auto-revert: not confirmed in time, previous profile restored.";
        }
      }, 1000);
    } else {
      notice =
        "Plan is valid. Export the KDL below into your niri config (or the Studio overlay) to make it persistent.";
    }
  }
  function stopRevertTimerOnly() {
    if (revertTimer) clearInterval(revertTimer);
    revertTimer = null;
  }
  function confirmKeep() {
    stopRevert();
    notice =
      "Confirmed. Export the KDL below to persist this profile; temporary niri msg changes are forgotten when the config changes.";
    if (draft) current = JSON.parse(JSON.stringify(draft)) as DisplayProfile;
    void refreshPlan().catch((e) => (error = errorMessage(e)));
  }

  onMount(load);
</script>

<section class="deck" aria-labelledby="display-deck-heading">
  <header class="deck-top">
    <button
      type="button"
      class="identify"
      aria-pressed={identify}
      onclick={() => (identify = !identify)}
    >
      <span class="ring" aria-hidden="true"></span> IDENTIFY
    </button>
    <h2 id="display-deck-heading"><span class="dot" aria-hidden="true"></span>DISPLAY DECK</h2>
    <span class="active-count">{activeCount}/{draft?.outputs.length ?? 0} active</span>
  </header>

  {#if !inDesktopShell}
    <p class="muted">Open in the desktop shell to edit display profiles.</p>
  {:else if error}
    <p class="error" role="alert">{error}</p>
  {:else if draft && transform}
    <div class="deck-body">
      <div class="canvas-wrap">
        <div class="canvas-tools">
          <span class="layout-label">LAYOUT</span>
          <span class="spacer"></span>
          <button type="button" onclick={center}>◎ CENTER</button>
          <button type="button" onclick={reset}>↺ RESET</button>
        </div>
        <div class="canvas" role="application" aria-label="Display layout canvas">
          {#each draft.outputs as output, index (output.name)}
            <button
              type="button"
              class={[
                "monitor",
                { selected: output.name === selectedName },
                { disabled: !output.enabled },
                {
                  colliding: overlap.some(
                    ([a, b]) => a === output.name || b === output.name,
                  ),
                },
              ]}
              style={`left:${safeNumber(output.x * transform.scale + transform.offsetX, -10000, 10000, 0)}px;top:${safeNumber(output.y * transform.scale + transform.offsetY, -10000, 10000, 0)}px;width:${safeNumber(logicalSize(output).width * transform.scale, 0, 10000, 0)}px;height:${safeNumber(logicalSize(output).height * transform.scale, 0, 10000, 0)}px`}
              onpointerdown={(e) => onPointerDown(e, output)}
              onpointermove={onPointerMove}
              onpointerup={onPointerUp}
              aria-label={`Select ${output.name}`}
            >
              {#if identify}
                <span class="badge">{index + 1}</span>
              {/if}
              <span class="monitor-name">{output.name}</span>
              <span class="monitor-mode">{modeLabel(output.mode)}</span>
            </button>
          {/each}
        </div>
        {#if overlap.length}
          <p class="error" role="alert">
            Overlap: {overlap.map(([a, b]) => `${a} × ${b}`).join(", ")} — the
            compositor would move these automatically.
          </p>
        {/if}
        <p class="muted small">
          Sample profile. Live output discovery is unverified, so nothing here
          changes your real displays; APPLY validates the plan and shows the
          persistent KDL export.
        </p>
      </div>

      {#if selected}
        <aside class="panel" aria-label="Selected output settings">
          <h3>
            {selected.name}
            {#if selected.enabled}<span class="pill">ACTIVE</span>{/if}
          </h3>
          <p class="muted">{selected.label ?? "Unknown display"}</p>

          <label class="row">
            <span>Enabled</span>
            <input
              type="checkbox"
              class="switch"
              checked={selected.enabled}
              onchange={(e) =>
                updateSelected({
                  enabled: (e.currentTarget as HTMLInputElement).checked,
                })}
            />
          </label>

          <label class="row">
            <span>Resolution</span>
            <select
              value={String(
                (selected.availableModes ?? [selected.mode]).findIndex(
                  (m) =>
                    m.width === selected.mode.width &&
                    m.height === selected.mode.height,
                ),
              )}
              onchange={(e) =>
                setMode(Number((e.currentTarget as HTMLSelectElement).value))}
            >
              {#each selected.availableModes ?? [selected.mode] as mode, i}
                <option value={String(i)}>{modeLabel(mode)}</option>
              {/each}
            </select>
          </label>

          <label class="row">
            <span>Refresh</span>
            <select
              value={String(selected.mode.refreshMhz)}
              onchange={(e) =>
                updateSelected({
                  mode: {
                    ...selected.mode,
                    refreshMhz: Number(
                      (e.currentTarget as HTMLSelectElement).value,
                    ),
                  },
                })}
            >
              {#each [...new Set((selected.availableModes ?? [selected.mode]).map((m) => m.refreshMhz))] as refresh}
                <option value={String(refresh)}>
                  {refreshLabel({ ...selected.mode, refreshMhz: refresh })}
                </option>
              {/each}
            </select>
          </label>

          <label class="row">
            <span>Scale</span>
            <select
              value={String(selected.scaleMilli)}
              onchange={(e) =>
                updateSelected({
                  scaleMilli: Number(
                    (e.currentTarget as HTMLSelectElement).value,
                  ),
                })}
            >
              {#each [1000, 1250, 1500, 1750, 2000] as scale}
                <option value={String(scale)}>{(scale / 1000).toFixed(2)}</option>
              {/each}
            </select>
          </label>

          <label class="row">
            <span>Rotation</span>
            <select
              value={selected.transform}
              onchange={(e) =>
                updateSelected({
                  transform: (e.currentTarget as HTMLSelectElement).value,
                })}
            >
              <option value="normal">0°</option>
              <option value="rotate-90">90° ↺</option>
              <option value="rotate-180">180°</option>
              <option value="rotate-270">270° ↺</option>
              <option value="flipped">Flipped</option>
            </select>
          </label>

          <div class="row">
            <span>Position</span>
            <span class="position">
              <label>
                X
                <input
                  type="number"
                  value={selected.x}
                  onchange={(e) =>
                    updateSelected({
                      x: Number((e.currentTarget as HTMLInputElement).value),
                    })}
                />
              </label>
              <label>
                Y
                <input
                  type="number"
                  value={selected.y}
                  onchange={(e) =>
                    updateSelected({
                      y: Number((e.currentTarget as HTMLInputElement).value),
                    })}
                />
              </label>
            </span>
          </div>

          <label class="row">
            <span>VRR</span>
            <select
              value={selected.vrr}
              disabled={selected.vrrSupported === false}
              onchange={(e) =>
                updateSelected({
                  vrr: (e.currentTarget as HTMLSelectElement)
                    .value as OutputConfig["vrr"],
                })}
            >
              <option value="off">Off</option>
              <option value="on">On</option>
              <option value="on-demand">On demand</option>
            </select>
          </label>
          {#if selected.vrrSupported === false}
            <p class="muted small">This output does not support VRR.</p>
          {:else if selected.vrrSupported === undefined}
            <p class="muted small">VRR support unknown for this output.</p>
          {/if}
        </aside>
      {/if}
    </div>

    {#if plan}
      <div class="plan">
        {#if plan.issues.length}
          <ul class="error">
            {#each plan.issues as issue}
              <li>{issue.path}: {issue.message}</li>
            {/each}
          </ul>
        {/if}
        {#if plan.changes.length}
          <p>
            Changes:
            {#each plan.changes as change}
              <span class={["chip", { risky: change.risky }]}>
                {change.output} {change.field}: {change.from} → {change.to}
                {change.risky ? "(auto-revert)" : ""}
              </span>
            {/each}
          </p>
        {/if}
        <details>
          <summary>Persistent KDL export + temporary apply commands</summary>
          <pre>{plan.kdl}</pre>
          <pre>{plan.applyArgv.map((c) => c.join(" ")).join("\n")}</pre>
          <ul class="muted small">
            {#each plan.featureStatus as [id, status, note]}
              <li><strong>{id}</strong>: {status} — {note}</li>
            {/each}
          </ul>
        </details>
      </div>
    {/if}

    {#if notice}
      <p class="notice" role="status">{notice}</p>
    {/if}

    <footer class="deck-foot">
      {#if revertCountdown !== null}
        <span class="countdown" role="timer">
          Reverting in {revertCountdown} s unless you confirm
        </span>
        <button type="button" class="apply" onclick={confirmKeep}>
          KEEP CHANGES
        </button>
      {:else}
        <button
          type="button"
          class="apply"
          disabled={busy || !plan?.valid}
          onclick={apply}
        >
          APPLY
        </button>
      {/if}
    </footer>
  {/if}
</section>

<style>
  .deck {
    --deck-bg: #171210;
    --deck-panel: #1f1916;
    --deck-line: #4a3a33;
    --deck-text: #f3e9e2;
    --deck-muted: #b8a49a;
    --deck-accent: #f2a7a0;
    --deck-accent-ink: #2a1512;
    background:
      radial-gradient(40rem 18rem at 30% -10%, rgba(242, 167, 160, 0.14), transparent 60%),
      var(--deck-bg);
    color: var(--deck-text);
    border: 1px solid var(--deck-line);
    border-radius: 18px;
    padding: 1rem 1.25rem 1.25rem;
    margin: 1.5rem 0;
  }
  .deck-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    border-bottom: 1px solid var(--deck-line);
    padding-bottom: 0.75rem;
  }
  .deck-top h2 {
    letter-spacing: 0.35em;
    font-size: 1rem;
    margin: 0;
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }
  .dot {
    width: 0.55rem;
    height: 0.55rem;
    border-radius: 50%;
    background: var(--deck-accent);
    display: inline-block;
  }
  .identify {
    letter-spacing: 0.2em;
    background: transparent;
    color: var(--deck-text);
    border: 1px solid var(--deck-line);
    border-radius: 10px;
    padding: 0.55rem 1rem;
    cursor: pointer;
  }
  .identify[aria-pressed="true"] {
    border-color: var(--deck-accent);
    color: var(--deck-accent);
  }
  .ring {
    display: inline-block;
    width: 0.7rem;
    height: 0.7rem;
    border: 2px solid currentColor;
    border-radius: 50%;
    margin-right: 0.4rem;
    vertical-align: -0.1rem;
  }
  .active-count {
    color: var(--deck-muted);
    letter-spacing: 0.08em;
  }
  .deck-body {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 19rem;
    gap: 1.25rem;
    margin-top: 1rem;
  }
  @media (max-width: 900px) {
    .deck-body {
      grid-template-columns: 1fr;
    }
  }
  .canvas-tools {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-bottom: 0.5rem;
  }
  .layout-label {
    letter-spacing: 0.25em;
    color: var(--deck-muted);
    font-size: 0.8rem;
  }
  .spacer {
    flex: 1;
  }
  .canvas-tools button {
    background: transparent;
    color: var(--deck-text);
    border: 1px solid var(--deck-line);
    border-radius: 999px;
    padding: 0.35rem 0.9rem;
    letter-spacing: 0.12em;
    cursor: pointer;
  }
  .canvas {
    position: relative;
    height: 500px;
    border: 1px solid color-mix(in srgb, var(--deck-line) 55%, transparent);
    border-radius: 14px;
    background:
      radial-gradient(24rem 12rem at 60% 0%, rgba(242, 167, 160, 0.08), transparent 60%),
      #120e0c;
    overflow: hidden;
    touch-action: none;
  }
  .monitor {
    position: absolute;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.25rem;
    background: color-mix(in srgb, var(--deck-panel) 88%, transparent);
    color: var(--deck-text);
    border: 1.5px solid #cbb59a;
    border-radius: 6px;
    cursor: grab;
    font: inherit;
    padding: 0.25rem;
  }
  .monitor:active {
    cursor: grabbing;
  }
  .monitor.selected {
    border-color: var(--deck-accent);
    box-shadow: 0 0 0 1px var(--deck-accent), 0 12px 32px rgba(0, 0, 0, 0.45);
  }
  .monitor.disabled {
    opacity: 0.35;
  }
  .monitor.colliding {
    border-color: #e47783;
    box-shadow: 0 0 0 1px #e47783;
  }
  .badge {
    position: absolute;
    top: 0.4rem;
    left: 0.4rem;
    background: var(--deck-accent);
    color: var(--deck-accent-ink);
    border-radius: 6px;
    padding: 0.1rem 0.45rem;
    font-weight: 700;
  }
  .monitor-name {
    letter-spacing: 0.14em;
    font-weight: 600;
  }
  .monitor-mode {
    color: var(--deck-muted);
    font-size: 0.85rem;
  }
  .panel {
    border-left: 1px solid var(--deck-line);
    padding-left: 1.25rem;
  }
  .panel h3 {
    margin: 0.2rem 0;
    letter-spacing: 0.1em;
    display: flex;
    gap: 0.6rem;
    align-items: center;
  }
  .pill {
    border: 1px solid var(--deck-accent);
    color: var(--deck-accent);
    border-radius: 999px;
    padding: 0.1rem 0.6rem;
    font-size: 0.7rem;
    letter-spacing: 0.18em;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    margin: 0.9rem 0;
    color: var(--deck-muted);
  }
  .row select,
  .row input[type="number"] {
    background: #120e0c;
    color: var(--deck-text);
    border: 1px solid var(--deck-line);
    border-radius: 8px;
    padding: 0.55rem 0.7rem;
    min-width: 9.5rem;
    font: inherit;
  }
  .position {
    display: flex;
    gap: 0.5rem;
  }
  .position input {
    min-width: 5.2rem;
    width: 5.2rem;
  }
  .switch {
    appearance: none;
    width: 3rem;
    height: 1.6rem;
    border-radius: 999px;
    border: 1px solid var(--deck-line);
    background: #120e0c;
    position: relative;
    cursor: pointer;
  }
  .switch::after {
    content: "";
    position: absolute;
    top: 0.18rem;
    left: 0.2rem;
    width: 1.15rem;
    height: 1.15rem;
    border-radius: 50%;
    background: var(--deck-muted);
    transition: transform 0.15s ease, background 0.15s ease;
  }
  .switch:checked {
    border-color: var(--deck-accent);
  }
  .switch:checked::after {
    transform: translateX(1.4rem);
    background: var(--deck-accent);
  }
  .plan {
    margin-top: 1rem;
    border-top: 1px solid var(--deck-line);
    padding-top: 0.75rem;
  }
  .chip {
    display: inline-block;
    border: 1px solid var(--deck-line);
    border-radius: 999px;
    padding: 0.15rem 0.6rem;
    margin: 0.15rem;
    font-size: 0.85rem;
  }
  .chip.risky {
    border-color: var(--deck-accent);
    color: var(--deck-accent);
  }
  pre {
    background: #120e0c;
    border: 1px solid var(--deck-line);
    border-radius: 10px;
    padding: 0.8rem;
    overflow: auto;
    font-size: 0.85rem;
  }
  .deck-foot {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 1rem;
    margin-top: 1rem;
  }
  .apply {
    background: var(--deck-accent);
    color: var(--deck-accent-ink);
    border: none;
    border-radius: 12px;
    padding: 0.85rem 2.2rem;
    letter-spacing: 0.25em;
    font-weight: 700;
    cursor: pointer;
  }
  .apply:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .countdown {
    color: var(--deck-accent);
  }
  .muted {
    color: var(--deck-muted);
  }
  .small {
    font-size: 0.85rem;
  }
  .error {
    color: #e47783;
  }
  .notice {
    color: var(--deck-accent);
  }
</style>
