<script lang="ts">
  import { t } from "./i18n";
  import {
    applyScene,
    captureScene,
    interpolateState,
    morphEasing,
    surfaceTemplates,
    syncConflicts,
    synchronizedWidgets,
    toggleGlass,
  } from "./morphLogic.js";
  import {
    applyBlueprint,
    blueprintDiff,
    paletteFromSamples,
  } from "./blueprintLogic.js";
  import { GLASS_PRESETS } from "./materialLogic.js";

  // Milestones U+V: morph surfaces + Scenes, and wallpaper
  // blueprints. Draft simulation only; the live desktop changes
  // only through an export plan, and live morph behaviour is
  // verified in a session (runbook), never claimed here.

  let surfaces = $state(surfaceTemplates());
  let selectedId = $state("island");
  let morphT = $state(0);
  let scenes = $state<any[]>([]);
  let sceneName = $state("");
  let activeScene = $state("");
  let sceneError = $state("");

  let glassState = $state<{ glassSaved: any }>({ glassSaved: null });
  let material = $state<any>({
    glass: { preset: "dark", ...GLASS_PRESETS.dark },
    motion: { preset: "spring" },
  });
  let glassOn = $state(true);

  const selected = $derived(
    surfaces.find((surface) => surface.id === selectedId) ?? surfaces[0],
  );
  const preview = $derived(
    interpolateState(selected.collapsed, selected.expanded, morphEasing(morphT)),
  );
  const syncGroups = $derived([...synchronizedWidgets(surfaces).entries()]);
  const conflicts = $derived(syncConflicts(surfaces));

  function animateMorph(target: number) {
    const from = morphT;
    const start = performance.now();
    const step = (now: number) => {
      const progress = Math.min(1, (now - start) / 450);
      morphT = from + (target - from) * progress;
      if (progress < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  function saveScene() {
    const id = sceneName
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "");
    const result = captureScene(scenes, id, sceneName || id, surfaces, material);
    if (result.error) {
      sceneError = result.error;
      return;
    }
    scenes = result.scenes ?? scenes;
    activeScene = id;
    sceneError = "";
    sceneName = "";
  }

  function useScene(id: string) {
    const result = applyScene(scenes, id);
    if (result.error) {
      sceneError = result.error;
      return;
    }
    surfaces = result.surfaces ?? surfaces;
    if (result.material) material = result.material;
    activeScene = result.activeScene ?? activeScene;
    selectedId = surfaces[0]?.id ?? selectedId;
    sceneError = "";
  }

  function flipGlass() {
    const result = toggleGlass(glassState, material);
    glassState = result.state;
    material = result.material;
    glassOn = result.glassOn;
  }

  // --- Blueprint (V) ---
  const SAMPLE_SETS: Record<string, { hex: string; weight: number }[]> = {
    violet: [
      { hex: "#101018", weight: 0.5 },
      { hex: "#181828", weight: 0.2 },
      { hex: "#7c5cff", weight: 0.15 },
      { hex: "#2ee6c8", weight: 0.1 },
      { hex: "#f2f2f5", weight: 0.05 },
    ],
    ember: [
      { hex: "#1a0f0a", weight: 0.45 },
      { hex: "#3a1c10", weight: 0.25 },
      { hex: "#ff7a29", weight: 0.15 },
      { hex: "#ffc46b", weight: 0.1 },
      { hex: "#fff3e0", weight: 0.05 },
    ],
    forest: [
      { hex: "#0c1710", weight: 0.5 },
      { hex: "#17301f", weight: 0.25 },
      { hex: "#3fae6a", weight: 0.12 },
      { hex: "#a8d8a8", weight: 0.08 },
      { hex: "#eef5ee", weight: 0.05 },
    ],
  };
  let sampleSet = $state("violet");
  let lockAccent = $state(true);
  let protectAccent = $state(true);
  let currentPalette = $state([
    { role: "accent", hex: "#ff8800", locked: true },
    { role: "color1", hex: "#000000" },
  ]);
  const generated = $derived(
    paletteFromSamples(
      SAMPLE_SETS[sampleSet],
      lockAccent ? [{ role: "accent", hex: "#ff8800" }] : [],
      6,
    ).palette ?? [],
  );
  const blueprint = $derived({
    palette: generated.map((color) => ({
      ...color,
      locked: color.role === "accent",
    })),
  });
  const diff = $derived(
    blueprintDiff(currentPalette, blueprint, protectAccent ? ["accent"] : []),
  );

  function applyGenerated() {
    currentPalette = applyBlueprint(
      currentPalette,
      blueprint,
      protectAccent ? ["accent"] : [],
    );
  }
</script>

<section aria-labelledby="morph-heading">
  <h2 id="morph-heading">{$t("nav.morph")}</h2>
  <p>{$t("morph.intro")}</p>

  <h3>{$t("morph.surfaces")}</h3>
  <div class="row" role="group" aria-label={$t("morph.surfaces")}>
    {#each surfaces as surface (surface.id)}
      <button
        type="button"
        class="chip chip-button"
        aria-pressed={selectedId === surface.id}
        onclick={() => (selectedId = surface.id)}
      >
        {$t(`morph.kind.${surface.kind}`)} · {surface.label}
      </button>
    {/each}
  </div>
  <p>
    {$t("morph.trigger")}: {$t(`morph.trigger.${selected.trigger}`)} ·
    {selected.collapsed.width}×{selected.collapsed.height} →
    {selected.expanded.width}×{selected.expanded.height}
  </p>
  <div class="morph-stage" aria-hidden="true">
    <div
      class="morph-surface"
      style="width:{Math.min(preview.width, 720)}px;height:{Math.min(
        preview.height,
        320,
      )}px;border-radius:{preview.radius}px;opacity:{material.glass.opacity}"
    >
      {#each selected.widgets as slot (slot.widget)}
        <span class="chip">{slot.widget}{slot.syncGroup ? " ⟳" : ""}</span>
      {/each}
    </div>
  </div>
  <div class="row">
    <button type="button" class="chip chip-button" onclick={() => animateMorph(1)}>
      {$t("morph.expand")}
    </button>
    <button type="button" class="chip chip-button" onclick={() => animateMorph(0)}>
      {$t("morph.collapse")}
    </button>
    <input
      type="range"
      min="0"
      max="1"
      step="0.01"
      bind:value={morphT}
      aria-label={$t("morph.scrub")}
    />
  </div>

  <h3>{$t("morph.sync")}</h3>
  {#if conflicts.length}
    <p class="status-error" role="alert">
      {$t("morph.syncConflict", { groups: conflicts.join(", ") })}
    </p>
  {/if}
  <ul>
    {#each syncGroups as [group, placements] (group)}
      <li>
        {group}: {placements.map((p) => `${p.surface} (${p.widget})`).join(" + ")}
      </li>
    {/each}
  </ul>

  <h3>{$t("morph.scenes")}</h3>
  <div class="row">
    <input
      type="text"
      bind:value={sceneName}
      placeholder={$t("morph.sceneName")}
      aria-label={$t("morph.sceneName")}
    />
    <button type="button" class="chip chip-button" onclick={saveScene}>
      {$t("morph.captureScene")}
    </button>
    {#each scenes as scene (scene.id)}
      <button
        type="button"
        class="chip chip-button"
        aria-pressed={activeScene === scene.id}
        onclick={() => useScene(scene.id)}
      >
        {scene.name}
      </button>
    {/each}
  </div>
  {#if sceneError}<p class="status-error" role="alert">{sceneError}</p>{/if}

  <h3>{$t("morph.glassToggle")}</h3>
  <p>{$t("morph.glassToggleIntro")}</p>
  <button type="button" class="chip chip-button" aria-pressed={glassOn} onclick={flipGlass}>
    {glassOn ? $t("morph.glassOn") : $t("morph.glassOff")}
  </button>

  <h3>{$t("blueprint.title")}</h3>
  <p>{$t("blueprint.intro")}</p>
  <div class="row" role="group" aria-label={$t("blueprint.sampleSet")}>
    {#each Object.keys(SAMPLE_SETS) as name (name)}
      <button
        type="button"
        class="chip chip-button"
        aria-pressed={sampleSet === name}
        onclick={() => (sampleSet = name)}
      >
        {$t(`blueprint.set.${name}`)}
      </button>
    {/each}
  </div>
  <div class="row">
    {#each generated as color (color.role)}
      <span class="swatch" style="background:{color.hex}" title="{color.role} {color.hex}">
      </span>
      <span>{color.role} {color.hex}</span>
    {/each}
  </div>
  <label>
    <input type="checkbox" bind:checked={lockAccent} />
    {$t("blueprint.lockAccent")}
  </label>
  <label>
    <input type="checkbox" bind:checked={protectAccent} />
    {$t("blueprint.protectAccent")}
  </label>

  <h4>{$t("blueprint.diff")}</h4>
  {#if diff.length === 0}
    <p>{$t("blueprint.noDiff")}</p>
  {:else}
    <ul>
      {#each diff as change (change.field)}
        <li>
          {change.field}: {change.from || "—"} → {change.to}
          {#if change.protected}({$t("blueprint.protected")}){/if}
        </li>
      {/each}
    </ul>
  {/if}
  <button type="button" class="chip chip-button" onclick={applyGenerated}>
    {$t("blueprint.apply")}
  </button>
  <p>{$t("blueprint.honest")}</p>
</section>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: center;
    margin: 0.5rem 0;
  }
  .morph-stage {
    display: grid;
    place-items: center;
    min-height: 200px;
    padding: 1rem;
    border: 1px solid var(--border, #8884);
    border-radius: 16px;
    overflow: hidden;
  }
  .morph-surface {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-content: center;
    justify-content: center;
    max-width: 100%;
    background: linear-gradient(135deg, #7c5cff55, #2ee6c833);
    border: 1px solid #ffffff55;
    backdrop-filter: blur(12px);
  }
  .swatch {
    display: inline-block;
    width: 28px;
    height: 28px;
    border-radius: 8px;
    border: 1px solid #8886;
  }
</style>
