<script lang="ts">
  import { t } from "./i18n";
  import {
    defaultSpatialLayer,
    effectiveFps,
    planSpatialExport,
    semanticLevel,
    shaderState,
    validateSpatial,
  } from "./spatialLogic.js";

  // Milestone Y: spatial desktop runtime editor. Draft only:
  // the overview zooms cards, never live windows, and the shader
  // wallpaper preview stops animating exactly when the real one
  // would sleep (0 fps at rest).

  let layer = $state<any>(defaultSpatialLayer());
  let zoom = $state(0.8);
  let query = $state("");
  let idleSeconds = $state(0);
  let gaming = $state(false);
  let locked = $state(false);
  let reducedMotion = $state(false);
  let exportText = $state("");

  const level = $derived(semanticLevel(layer.overview, zoom));
  const errors = $derived(validateSpatial(layer));
  const plan = $derived(planSpatialExport(layer));
  const shaderNow = $derived(
    shaderState(layer.shader, idleSeconds, gaming, locked, reducedMotion),
  );
  const fps = $derived(
    effectiveFps(layer.shader, idleSeconds, gaming, locked, reducedMotion),
  );
  const visibleSpaces = $derived(
    layer.spaces.filter(
      (s: any) =>
        !query ||
        s.label.toLowerCase().includes(query.toLowerCase()) ||
        (s.topicLabel ?? "").toLowerCase().includes(query.toLowerCase()),
    ),
  );

  function showExport() {
    exportText = plan.files
      .map((f: any) => `--- ${f.path}\n${f.content}`)
      .join("\n");
  }

  function downloadExport() {
    const file = plan.files.find((f: any) => f.path === "spatial/spaces.json");
    if (!file) return;
    const url = URL.createObjectURL(
      new Blob([file.content], { type: "application/json" }),
    );
    const a = document.createElement("a");
    a.href = url;
    a.download = "spaces.json";
    a.click();
    URL.revokeObjectURL(url);
  }
</script>

<section aria-labelledby="spatial-heading">
  <h2 id="spatial-heading">{$t("spatial.title")}</h2>
  <p>{$t("spatial.intro")}</p>
  <p class="muted small">{$t("spatial.honesty")}</p>

  <h3>{$t("spatial.overview")}</h3>
  <label>
    {$t("spatial.layout")}
    <select bind:value={layer.overview.layout}>
      <option value="canvas">{$t("spatial.layout.canvas")}</option>
      <option value="grid">{$t("spatial.layout.grid")}</option>
      <option value="cube-visual">{$t("spatial.layout.cube")}</option>
    </select>
  </label>
  <label>
    {$t("spatial.zoom")} ({zoom.toFixed(2)}×)
    <input
      type="range"
      min={layer.overview.zoomMin}
      max={layer.overview.zoomMax}
      step="0.05"
      bind:value={zoom}
    />
  </label>
  <p class="muted small">
    {$t("spatial.level", { level: $t(`spatial.level.${level}`) })}
  </p>
  {#if layer.overview.search}
    <input
      type="search"
      bind:value={query}
      placeholder={$t("spatial.searchPlaceholder")}
      aria-label={$t("spatial.searchPlaceholder")}
    />
  {/if}

  <div
    class={{ "spatial-plate": true, cube: layer.overview.layout === "cube-visual" }}
    style="--zoom:{zoom}"
  >
    {#each visibleSpaces as space (space.id)}
      <article
        class="spatial-card"
        style="border-color:{space.ambience.accent};background:color-mix(in srgb, {space.ambience.tint} {Math.round(space.ambience.tintStrength * 100)}%, transparent)"
      >
        <strong>{space.label}</strong>
        <small>{space.workspace}</small>
        {#if level !== "cards" && space.topicLabel}
          <small>{space.topicLabel}</small>
        {/if}
        {#if level === "live"}
          <small>{$t("spatial.apps", { list: space.apps.join(", ") })}</small>
          <small>{space.ambience.temperatureK} K</small>
        {/if}
      </article>
    {/each}
    {#each layer.pins as pin (pin.id)}
      <span
        class={{ "spatial-pin": true, screen: pin.scope === "screen" }}
        title={$t(`spatial.pinScope.${pin.scope}`)}
      >
        {pin.widgetKind}
      </span>
    {/each}
  </div>

  <h3>{$t("spatial.spaces")}</h3>
  {#each layer.spaces as space (space.id)}
    <div class="spatial-space-row">
      <strong>{space.label}</strong>
      <label>
        {$t("spatial.accent")}
        <input type="color" bind:value={space.ambience.accent} />
      </label>
      <label>
        {$t("spatial.temperature")}
        <input
          type="number"
          min="2700"
          max="6500"
          step="100"
          bind:value={space.ambience.temperatureK}
        />
      </label>
      <span class="muted small">
        {$t("spatial.apps", { list: space.apps.join(", ") })}
      </span>
    </div>
  {/each}

  <h3>{$t("spatial.pins")}</h3>
  <ul>
    {#each layer.pins as pin (pin.id)}
      <li>
        {pin.widgetKind} · {$t(`spatial.pinScope.${pin.scope}`)}
        {#if pin.spaceId}· {pin.spaceId}{/if}
      </li>
    {/each}
  </ul>

  <h3>{$t("spatial.shader")}</h3>
  <div
    class={{ "spatial-shader": true, animating: shaderNow === "active" }}
    style="background:linear-gradient(120deg, {layer.shader.colors.join(', ')})"
    aria-hidden="true"
  ></div>
  <label>
    {$t("spatial.shaderKind")}
    <select bind:value={layer.shader.kind}>
      <option value="none">none</option>
      <option value="gradient">gradient</option>
      <option value="aurora">aurora</option>
      <option value="rain">rain</option>
      <option value="grid">grid</option>
    </select>
  </label>
  <label>
    {$t("spatial.fpsCap")}
    <input type="number" min="0" max="60" bind:value={layer.shader.fpsCap} />
  </label>
  <label>
    {$t("spatial.sleepAfter")}
    <input
      type="number"
      min="0"
      max="3600"
      bind:value={layer.shader.sleepAfterSeconds}
    />
  </label>
  <label>
    {$t("spatial.idle")}
    <input type="range" min="0" max="300" step="5" bind:value={idleSeconds} />
    {idleSeconds}s
  </label>
  <label>
    <input type="checkbox" bind:checked={gaming} />
    {$t("spatial.gaming")}
  </label>
  <label>
    <input type="checkbox" bind:checked={locked} />
    {$t("spatial.locked")}
  </label>
  <label>
    <input type="checkbox" bind:checked={reducedMotion} />
    {$t("spatial.reducedMotion")}
  </label>
  <p aria-live="polite">
    {$t("spatial.shaderState", { state: $t(`spatial.state.${shaderNow}`), fps })}
  </p>

  {#if errors.length}
    <p class="error" role="alert">{$t("spatial.invalid")}: {errors.join("; ")}</p>
  {/if}

  <div class="spatial-export-actions">
    <button type="button" onclick={showExport}>{$t("spatial.exportPreview")}</button>
    <button type="button" onclick={downloadExport} disabled={errors.length > 0}>
      {$t("spatial.exportDownload")}
    </button>
  </div>
  {#if plan.warnings.length}
    <ul class="muted small">
      {#each plan.warnings as warning (warning)}<li>{warning}</li>{/each}
    </ul>
  {/if}
  {#if exportText}
    <pre class="spatial-export">{exportText}</pre>
  {/if}
</section>

<style>
  .spatial-plate {
    display: flex; flex-wrap: wrap; gap: 1rem; align-items: stretch;
    border: 1px solid var(--border, #444); border-radius: 16px;
    padding: 1rem; margin: 0.5rem 0; overflow: hidden;
  }
  .spatial-plate.cube { perspective: 900px; }
  .spatial-plate.cube .spatial-card { transform: rotateY(-14deg); }
  .spatial-card {
    border: 2px solid; border-radius: 16px; padding: 0.8rem;
    display: flex; flex-direction: column; gap: 0.25rem;
    min-width: calc(150px * var(--zoom, 1));
    transition: min-width 180ms ease;
  }
  .spatial-pin {
    align-self: flex-start; border: 1px dashed currentColor;
    border-radius: 999px; padding: 0.15rem 0.6rem;
  }
  .spatial-pin.screen { border-style: solid; }
  .spatial-space-row {
    display: flex; flex-wrap: wrap; gap: 0.75rem; align-items: center;
    margin: 0.35rem 0;
  }
  .spatial-shader {
    height: 120px; border-radius: 16px; margin: 0.5rem 0;
    background-size: 200% 200%;
  }
  .spatial-shader.animating { animation: spatial-drift 12s ease-in-out infinite alternate; }
  @keyframes spatial-drift {
    from { background-position: 0% 50%; }
    to { background-position: 100% 50%; }
  }
  @media (prefers-reduced-motion: reduce) {
    .spatial-shader.animating { animation: none; }
    .spatial-card { transition: none; }
  }
  .spatial-export-actions { display: flex; flex-wrap: wrap; gap: 0.5rem; margin: 0.5rem 0; }
  .spatial-export { overflow: auto; max-height: 420px; white-space: pre-wrap; }
  label { display: inline-flex; gap: 0.35rem; align-items: center; margin: 0.25rem 0.75rem 0.25rem 0; }
</style>
