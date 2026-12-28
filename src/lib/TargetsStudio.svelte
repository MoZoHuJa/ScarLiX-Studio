<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "./i18n";
  import { targetsMatrix } from "./api";
  import {
    capabilityColumns,
    cellFor,
    supportCounts,
    zoomCapableTargets,
  } from "./targetsLogic.js";
  import type { TargetCapabilities } from "./types";

  // Milestone X: capability / degradation matrix for every export
  // target. The backend owns the facts; this section only renders
  // them honestly — editor zoom is not desktop zoom, and only a
  // canvas compositor (driftwm) zooms live windows.

  let { inDesktopShell }: { inDesktopShell: boolean } = $props();

  let matrix = $state<TargetCapabilities[]>([]);
  let selectedId = $state("driftwm");
  let error = $state("");

  const columns = $derived(capabilityColumns(matrix));
  const selected = $derived(
    matrix.find((target) => target.id === selectedId) ?? matrix[0],
  );
  const zoomTargets = $derived(zoomCapableTargets(matrix));
  const counts = $derived(supportCounts(selected));

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as { message?: string };
    return err?.message ?? String(e);
  }

  onMount(async () => {
    if (!inDesktopShell) return;
    try {
      matrix = await targetsMatrix();
    } catch (e) {
      error = errorMessage(e);
    }
  });
</script>

<section aria-labelledby="targets-heading" class="targets-studio">
  <h2 id="targets-heading"><span class="dot"></span>{$t("targets.title")}</h2>
  <p class="muted">{$t("targets.intro")}</p>
  <p class="muted small">
    {$t("targets.zoomHonesty", { targets: zoomTargets.join(", ") || "—" })}
  </p>

  {#if error}
    <p class="error" role="alert">{error}</p>
  {:else if !inDesktopShell}
    <p class="muted">{$t("targets.needsDesktop")}</p>
  {:else if matrix.length === 0}
    <p class="muted">{$t("targets.loading")}</p>
  {:else}
    <div class="matrix-wrap">
      <table class="matrix">
        <thead>
          <tr>
            <th>{$t("targets.target")}</th>
            {#each columns as capability (capability)}
              <th title={capability}>{$t(`targets.cap.${capability}`)}</th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each matrix as target (target.id)}
            <tr class={selected?.id === target.id ? "active" : ""}>
              <th>
                <button
                  type="button"
                  class="target-pick"
                  onclick={() => (selectedId = target.id)}
                >
                  {target.label}
                </button>
                <span class="chip status-{target.status}">{target.status}</span>
              </th>
              {#each columns as capability (capability)}
                <td>
                  <span
                    class="chip support-{cellFor(target, capability).support}"
                    title={cellFor(target, capability).degradation ||
                      cellFor(target, capability).support}
                  >
                    {$t(`targets.support.${cellFor(target, capability).support}`)}
                  </span>
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    {#if selected}
      <article class="target-detail">
        <h3>{selected.label}</h3>
        <p class="muted small">{selected.note}</p>
        <p class="muted small">
          {$t("targets.counts", {
            supported: counts.supported,
            partial: counts.partial,
            unsupported: counts.unsupported,
            unknown: counts.unknown,
          })}
        </p>
        <ul class="degradations">
          {#each selected.cells.filter((c) => c.support !== "supported") as cell (cell.capability)}
            <li>
              <span class="chip support-{cell.support}">
                {$t(`targets.support.${cell.support}`)}
              </span>
              <strong>{$t(`targets.cap.${cell.capability}`)}</strong>
              <span class="muted">{cell.degradation}</span>
            </li>
          {/each}
        </ul>
      </article>
    {/if}
  {/if}
</section>

<style>
  .matrix-wrap {
    overflow-x: auto;
  }
  .matrix {
    border-collapse: collapse;
    font-size: 0.9rem;
  }
  .matrix th,
  .matrix td {
    padding: 0.3rem 0.4rem;
    text-align: left;
    vertical-align: top;
  }
  .matrix tr.active th {
    color: var(--studio-primary);
  }
  .target-pick {
    background: none;
    border: none;
    color: inherit;
    cursor: pointer;
    font: inherit;
    padding: 0;
    text-align: left;
  }
  .support-supported {
    color: var(--studio-success, #7ee0a3);
  }
  .support-partial {
    color: var(--studio-warning, #ffd479);
  }
  .support-unsupported {
    color: var(--studio-danger, #ff8a8a);
  }
  .support-unknown {
    color: var(--studio-muted, #9aa4b5);
  }
  .degradations {
    list-style: none;
    padding: 0;
    display: grid;
    gap: 0.35rem;
  }
</style>
