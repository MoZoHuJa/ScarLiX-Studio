<script lang="ts">
  import { t } from "./i18n";
  import {
    audioBars,
    audioEffectiveFps,
    audioState,
    defaultCompanionLayer,
    elasticStretch,
    pageForContext,
    planCompanionExport,
    springStep,
    validateCompanion,
  } from "./companionLogic.js";

  // Milestone Z: companion deck + advanced effects editor.
  // Draft only: Studio runs no LAN server, tiles carry action
  // ids only, audio preview uses a simulated level (no mic),
  // and the Lottie preview is an honest placeholder.

  let layer = $state<any>(defaultCompanionLayer());
  let locked = $state(false);
  let meeting = $state(false);
  let agentActive = $state(false);
  let gaming = $state(false);
  let reducedMotion = $state(false);
  let idleSeconds = $state(0);
  let level = $state(0.7);
  let exportText = $state("");

  const errors = $derived(validateCompanion(layer));
  const plan = $derived(planCompanionExport(layer));
  const page = $derived(
    pageForContext(layer.deck, { locked, meeting, agentActive, gaming, idleSeconds }),
  );
  const audio = $derived(layer.audio[0]);
  const aState = $derived(
    audio ? audioState(audio, idleSeconds, gaming, locked, reducedMotion) : "off",
  );
  const aFps = $derived(
    audio ? audioEffectiveFps(audio, idleSeconds, gaming, locked, reducedMotion) : 0,
  );
  const bars = $derived(audio ? audioBars(aState === "active" ? level : 0, audio.bands) : []);

  // Elastic drag demo: pointer drag stretches with resistance,
  // release springs back via the same pure step as the core.
  let dragOffset = $state(0);
  let dragging = false;
  let dragStartX = 0;
  let springTimer: ReturnType<typeof setInterval> | undefined;

  function onPointerDown(event: PointerEvent) {
    dragging = true;
    dragStartX = event.clientX - dragOffset;
    if (springTimer) clearInterval(springTimer);
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }
  function onPointerMove(event: PointerEvent) {
    if (!dragging) return;
    dragOffset = elasticStretch(layer.elastic, event.clientX - dragStartX, reducedMotion);
  }
  function onPointerUp() {
    dragging = false;
    if (reducedMotion && layer.elastic.respectReducedMotion) {
      dragOffset = 0;
      return;
    }
    let velocity = 0;
    springTimer = setInterval(() => {
      const [offset, v] = springStep(layer.elastic, dragOffset, velocity, 1 / 60);
      dragOffset = offset;
      velocity = v;
      if (offset === 0 && v === 0 && springTimer) clearInterval(springTimer);
    }, 16);
  }

  function showExport() {
    exportText = plan.files.map((f: any) => `--- ${f.path}\n${f.content}`).join("\n");
  }
  function downloadExport() {
    const file = plan.files.find((f: any) => f.path === "companion/deck.json");
    if (!file) return;
    const url = URL.createObjectURL(new Blob([file.content], { type: "application/json" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = "deck.json";
    a.click();
    URL.revokeObjectURL(url);
  }
</script>

<section aria-labelledby="companion-heading">
  <h2 id="companion-heading">{$t("companion.title")}</h2>
  <p>{$t("companion.intro")}</p>
  <p class="muted small">{$t("companion.honesty")}</p>

  <h3>{$t("companion.deck")}</h3>
  <label>
    {$t("companion.device")}
    <select bind:value={layer.deck.device}>
      <option value="phone">{$t("companion.device.phone")}</option>
      <option value="tablet">{$t("companion.device.tablet")}</option>
    </select>
  </label>
  <label><input type="checkbox" bind:checked={locked} /> {$t("companion.context.locked")}</label>
  <label><input type="checkbox" bind:checked={meeting} /> {$t("companion.context.meeting")}</label>
  <label><input type="checkbox" bind:checked={agentActive} /> {$t("companion.context.agent")}</label>
  <label><input type="checkbox" bind:checked={gaming} /> {$t("companion.context.gaming")}</label>
  <label>
    {$t("companion.idle")}
    <input type="range" min="0" max="900" step="30" bind:value={idleSeconds} />
    {idleSeconds}s
  </label>
  <p aria-live="polite">{$t("companion.pageNow", { page: page?.label ?? "—" })}</p>

  {#if page}
    <div
      class={{ "companion-phone": true, tablet: layer.deck.device === "tablet" }}
      style="--cols:{page.columns}"
    >
      {#each page.tiles as tile (tile.id)}
        <div class="companion-tile" style="border-color:{tile.accent}">
          <strong>{tile.label}</strong>
          <small>{tile.glyph}</small>
          {#if tile.stateKind !== "none"}<small>{tile.stateKind} · {tile.stateKey}</small>{/if}
          {#if tile.actionId}<small>{tile.actionId}</small>{/if}
        </div>
      {/each}
    </div>
  {/if}

  {#if audio}
    <h3>{$t("companion.audio")}</h3>
    <label>
      {$t("companion.audioVisual")}
      <select bind:value={audio.visual}>
        <option value="bars">bars</option>
        <option value="ring">ring</option>
        <option value="glow">glow</option>
        <option value="wave">wave</option>
      </select>
    </label>
    <label>
      {$t("companion.audioSource")}
      <select bind:value={audio.source}>
        <option value="output">{$t("companion.audioSource.output")}</option>
        <option value="input">{$t("companion.audioSource.input")}</option>
      </select>
    </label>
    <label>
      {$t("companion.level")}
      <input type="range" min="0" max="1" step="0.05" bind:value={level} />
    </label>
    <div class="companion-bars" aria-hidden="true">
      {#each bars as bar, i (i)}
        <span style="height:{Math.max(4, bar * 72)}px;background:{audio.accent}"></span>
      {/each}
    </div>
    <p aria-live="polite">
      {$t("companion.audioState", { state: $t(`companion.state.${aState}`), fps: aFps })}
    </p>
  {/if}

  <h3>{$t("companion.elastic")}</h3>
  <p class="muted small">{$t("companion.elasticHint")}</p>
  <label><input type="checkbox" bind:checked={reducedMotion} /> {$t("companion.reducedMotion")}</label>
  <div class="companion-elastic-track">
    <button
      type="button"
      class="companion-elastic-tile"
      style="transform:translateX({dragOffset}px)"
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
    >
      {layer.elastic.stiffness} / {layer.elastic.damping}
    </button>
  </div>

  {#if layer.lottie.length}
    <h3>{$t("companion.lottie")}</h3>
    {#each layer.lottie as item (item.id)}
      <p class="muted small">{$t("companion.lottieHint", { asset: item.assetName })}</p>
      <label>
        {$t("companion.lottieTrigger")}
        <select bind:value={item.trigger}>
          <option value="hover">hover</option>
          <option value="click">click</option>
          <option value="loop">loop</option>
          <option value="state">state</option>
        </select>
      </label>
      <div
        class={{ "companion-lottie": true, animating: !reducedMotion }}
        aria-hidden="true"
      ></div>
    {/each}
  {/if}

  {#if errors.length}
    <p class="error" role="alert">{$t("companion.invalid")}: {errors.join("; ")}</p>
  {/if}

  <div class="companion-export-actions">
    <button type="button" onclick={showExport}>{$t("companion.exportPreview")}</button>
    <button type="button" onclick={downloadExport} disabled={errors.length > 0}>
      {$t("companion.exportDownload")}
    </button>
  </div>
  {#if plan.warnings.length}
    <ul class="muted small">
      {#each plan.warnings as warning (warning)}<li>{warning}</li>{/each}
    </ul>
  {/if}
  {#if exportText}<pre class="companion-export">{exportText}</pre>{/if}
</section>

<style>
  .companion-phone {
    display: grid; grid-template-columns: repeat(var(--cols, 3), 1fr);
    gap: 0.6rem; max-width: 340px; border: 2px solid var(--border, #444);
    border-radius: 28px; padding: 1rem; margin: 0.5rem 0;
  }
  .companion-phone.tablet { max-width: 560px; border-radius: 20px; }
  .companion-tile {
    border: 2px solid; border-radius: 16px; padding: 0.7rem;
    display: flex; flex-direction: column; gap: 0.2rem; min-height: 76px;
  }
  .companion-bars {
    display: flex; align-items: flex-end; gap: 3px; height: 80px;
    margin: 0.5rem 0;
  }
  .companion-bars span { width: 8px; border-radius: 4px 4px 0 0; transition: height 120ms ease; }
  .companion-elastic-track {
    border: 1px dashed var(--border, #444); border-radius: 16px;
    padding: 1rem; margin: 0.5rem 0; overflow: hidden;
  }
  .companion-elastic-tile {
    border-radius: 14px; padding: 0.8rem 1.2rem; cursor: grab; touch-action: none;
  }
  .companion-elastic-tile:active { cursor: grabbing; }
  .companion-lottie {
    width: 72px; height: 72px; border-radius: 50%; margin: 0.5rem 0;
    background: radial-gradient(circle, #a78bfa 0%, transparent 70%);
  }
  .companion-lottie.animating { animation: companion-pulse 1.6s ease-in-out infinite alternate; }
  @keyframes companion-pulse {
    from { transform: scale(0.8); opacity: 0.6; }
    to { transform: scale(1.1); opacity: 1; }
  }
  @media (prefers-reduced-motion: reduce) {
    .companion-lottie.animating { animation: none; }
    .companion-bars span { transition: none; }
  }
  .companion-export-actions { display: flex; flex-wrap: wrap; gap: 0.5rem; margin: 0.5rem 0; }
  .companion-export { overflow: auto; max-height: 420px; white-space: pre-wrap; }
  label { display: inline-flex; gap: 0.35rem; align-items: center; margin: 0.25rem 0.75rem 0.25rem 0; }
</style>
