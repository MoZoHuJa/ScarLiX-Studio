<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "./i18n";
  import {
    bentoPack,
    clampRectToPlate,
    createHistory,
    defaultCanvasElements,
    fitView,
    screenToWorld,
    semanticZoom,
    snapRect,
    zoomAt,
  } from "./canvasLogic.js";
  import {
    GLASS_PRESETS,
    MOTION_PRESETS,
    glassCss,
    readability,
    relativeLuminance,
    compositeOver,
    resolveMaterial,
    springEasing,
  } from "./materialLogic.js";

  // Milestone S+T: canvas editor of a simulated desktop plus the
  // glass/motion material system. This edits a draft simulation
  // only; the live desktop is never touched from here. Editor
  // zoom is not desktop zoom (see canvas.honestZoom): on
  // niri/Hyprland the design exports as layout + overview, a real
  // zoom of live windows needs a canvas compositor.
  const PLATE_W = 1600;
  const PLATE_H = 900;
  const STORAGE_KEY = "scarlix-studio.canvas-draft";

  type ElementKind = "bar" | "window" | "widget" | "island" | "dock";
  interface CanvasElement {
    id: string;
    kind: ElementKind;
    label: string;
    x: number;
    y: number;
    width: number;
    height: number;
    z: number;
    locked: boolean;
  }

  let elements = $state<CanvasElement[]>(defaultCanvasElements());
  let view = $state({ scale: 0.45, tx: 24, ty: 16 });
  let selectedId = $state("");
  let mode = $state<"free" | "bento">("free");
  let snapOn = $state(true);
  let grid = $state(16);
  let guides = $state<{ x: number[]; y: number[] }>({ x: [], y: [] });
  let glass = $state({ preset: "dark", ...GLASS_PRESETS.dark });
  let motion = $state({
    preset: "spring",
    ...MOTION_PRESETS.spring,
    reducedMotion: false,
    gamingFallback: true,
  });
  let blurSupported = $state(true);
  let gamingPreview = $state(false);
  let islandExpanded = $state(false);
  let viewportEl = $state<HTMLElement | null>(null);
  let counter = $state(100);

  const history = createHistory<CanvasElement[]>(50);
  let historyTick = $state(0);

  const selected = $derived(elements.find((e) => e.id === selectedId) ?? null);
  const semantic = $derived(semanticZoom(view.scale));
  const resolved = $derived(
    resolveMaterial(
      { glass, motion },
      { blurSupported, gaming: gamingPreview },
    ),
  );
  const glassStyle = $derived(glassCss(resolved.glass, blurSupported));
  const textColor = $derived(
    relativeLuminance(compositeOver(resolved.glass, "#20242c")) > 0.55
      ? "#14181f"
      : "#f5f7fa",
  );
  const readReport = $derived(readability(resolved.glass, textColor));
  const easing = $derived(springEasing(resolved.motion));
  const sorted = $derived([...elements].sort((a, b) => a.z - b.z));

  function snapshot() {
    return JSON.parse(JSON.stringify(elements)) as CanvasElement[];
  }
  function pushHistory() {
    history.push(snapshot());
    historyTick += 1;
  }
  function undo() {
    const prev = history.undo(snapshot());
    if (prev) elements = prev;
    historyTick += 1;
  }
  function redo() {
    const next = history.redo(snapshot());
    if (next) elements = next;
    historyTick += 1;
  }

  function persist() {
    try {
      localStorage.setItem(
        STORAGE_KEY,
        JSON.stringify({ elements, glass, motion, mode }),
      );
    } catch {
      // Draft persistence is best-effort only.
    }
  }
  $effect(() => {
    void elements;
    void glass;
    void motion;
    void mode;
    persist();
  });

  onMount(() => {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (raw) {
        const draft = JSON.parse(raw);
        if (Array.isArray(draft.elements) && draft.elements.length > 0) {
          elements = draft.elements;
        }
        if (draft.glass) glass = { ...glass, ...draft.glass };
        if (draft.motion) motion = { ...motion, ...draft.motion };
        if (draft.mode === "bento" || draft.mode === "free") mode = draft.mode;
      }
    } catch {
      // A corrupt draft falls back to the simulated desktop.
    }
    fit();
  });

  function viewportSize() {
    const box = viewportEl?.getBoundingClientRect();
    return { w: box?.width ?? 900, h: box?.height ?? 560 };
  }
  function fit() {
    const { w, h } = viewportSize();
    view = fitView(PLATE_W, PLATE_H, w, h, 24);
  }
  function actualSize() {
    const { w, h } = viewportSize();
    view = { scale: 1, tx: (w - PLATE_W) / 2, ty: (h - PLATE_H) / 2 };
  }
  function zoomStep(factor: number) {
    const { w, h } = viewportSize();
    view = zoomAt(view, { x: w / 2, y: h / 2 }, factor);
  }
  function zoomToSelection() {
    if (!selected) return;
    const { w, h } = viewportSize();
    const scale = Math.min(
      4,
      Math.max(0.1, Math.min(w / (selected.width + 80), h / (selected.height + 80))),
    );
    view = {
      scale,
      tx: w / 2 - (selected.x + selected.width / 2) * scale,
      ty: h / 2 - (selected.y + selected.height / 2) * scale,
    };
  }
  function onWheel(event: WheelEvent) {
    event.preventDefault();
    const box = viewportEl?.getBoundingClientRect();
    if (!box) return;
    const factor = event.deltaY < 0 ? 1.12 : 1 / 1.12;
    view = zoomAt(
      view,
      { x: event.clientX - box.left, y: event.clientY - box.top },
      factor,
    );
  }

  // Pointer interaction: drag element, resize by corner, pan by
  // dragging empty plate. History is pushed once at drag start.
  let drag: {
    kind: "move" | "resize" | "pan";
    id: string;
    startX: number;
    startY: number;
    orig: CanvasElement | null;
    origView: { scale: number; tx: number; ty: number };
    moved: boolean;
  } | null = null;

  function onElementDown(event: PointerEvent, el: CanvasElement, resize = false) {
    event.stopPropagation();
    selectedId = el.id;
    if (el.locked) return;
    pushHistory();
    drag = {
      kind: resize ? "resize" : "move",
      id: el.id,
      startX: event.clientX,
      startY: event.clientY,
      orig: { ...el },
      origView: { ...view },
      moved: false,
    };
    (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
  }
  function onPlateDown(event: PointerEvent) {
    selectedId = "";
    drag = {
      kind: "pan",
      id: "",
      startX: event.clientX,
      startY: event.clientY,
      orig: null,
      origView: { ...view },
      moved: false,
    };
  }
  function onPointerMove(event: PointerEvent) {
    if (!drag) return;
    const dx = (event.clientX - drag.startX) / view.scale;
    const dy = (event.clientY - drag.startY) / view.scale;
    if (Math.abs(event.clientX - drag.startX) + Math.abs(event.clientY - drag.startY) > 2) {
      drag.moved = true;
    }
    if (drag.kind === "pan") {
      view = {
        ...view,
        tx: drag.origView.tx + (event.clientX - drag.startX),
        ty: drag.origView.ty + (event.clientY - drag.startY),
      };
      return;
    }
    const orig = drag.orig;
    if (!orig) return;
    let rect = { ...orig };
    if (drag.kind === "move") {
      rect.x = orig.x + dx;
      rect.y = orig.y + dy;
    } else {
      rect.width = Math.max(48, orig.width + dx);
      rect.height = Math.max(36, orig.height + dy);
    }
    if (snapOn) {
      const others = elements.filter((e) => e.id !== drag!.id);
      const snapped = snapRect(rect, others, grid, 10 / view.scale);
      rect = { ...rect, ...snapped.rect };
      guides = snapped.guides;
    } else {
      guides = { x: [], y: [] };
    }
    rect = { ...rect, ...clampRectToPlate(rect, PLATE_W, PLATE_H) };
    elements = elements.map((e) => (e.id === drag!.id ? { ...e, ...rect } : e));
  }
  function onPointerUp() {
    if (drag && !drag.moved && drag.kind !== "pan") {
      // A plain click should not consume an undo step.
      history.undo(snapshot());
      historyTick += 1;
    }
    drag = null;
    guides = { x: [], y: [] };
  }

  function setMode(next: "free" | "bento") {
    if (next === mode) return;
    pushHistory();
    mode = next;
    if (next === "bento") {
      elements = bentoPack(elements, PLATE_W, PLATE_H, 24);
    }
  }
  function addElement(kind: ElementKind) {
    pushHistory();
    counter += 1;
    const el: CanvasElement = {
      id: `${kind}-${counter}`,
      kind,
      label: kindLabel(kind),
      x: 480 + (counter % 5) * 40,
      y: 300 + (counter % 5) * 32,
      width: kind === "island" ? 320 : 420,
      height: kind === "island" ? 72 : 280,
      z: Math.max(0, ...elements.map((e) => e.z)) + 1,
      locked: false,
    };
    elements = [...elements, el];
    selectedId = el.id;
  }
  function duplicateSelected() {
    if (!selected) return;
    pushHistory();
    counter += 1;
    const copy = {
      ...selected,
      id: `${selected.kind}-${counter}`,
      x: selected.x + 32,
      y: selected.y + 32,
      z: Math.max(0, ...elements.map((e) => e.z)) + 1,
      locked: false,
    };
    elements = [...elements, copy];
    selectedId = copy.id;
  }
  function removeSelected() {
    if (!selected || selected.locked) return;
    pushHistory();
    elements = elements.filter((e) => e.id !== selected.id);
    selectedId = "";
  }
  function toggleLock() {
    if (!selected) return;
    elements = elements.map((e) =>
      e.id === selected.id ? { ...e, locked: !e.locked } : e,
    );
  }
  function resetSimulation() {
    pushHistory();
    elements = defaultCanvasElements();
    selectedId = "";
    mode = "free";
    fit();
  }

  function kindLabel(kind: ElementKind): string {
    return $t(
      kind === "bar"
        ? "canvas.kindBar"
        : kind === "window"
          ? "canvas.kindWindow"
          : kind === "widget"
            ? "canvas.kindWidget"
            : kind === "island"
              ? "canvas.kindIsland"
              : "canvas.kindDock",
    );
  }

  function applyGlassPreset(name: string) {
    if (name === "custom") {
      glass = { ...glass, preset: "custom" };
      return;
    }
    const preset = GLASS_PRESETS[name as keyof typeof GLASS_PRESETS];
    if (preset) glass = { preset: name, ...preset };
  }
  function applyMotionPreset(name: string) {
    const preset = MOTION_PRESETS[name as keyof typeof MOTION_PRESETS];
    if (preset) motion = { ...motion, preset: name, ...preset };
  }
  function glassChanged() {
    glass = { ...glass, preset: "custom" };
  }

  const clockText = new Date().toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
  });
</script>

<section aria-labelledby="canvas-heading">
  <h2 id="canvas-heading">{$t("canvas.title")}</h2>
  <p class="muted">{$t("canvas.intro")}</p>
  <p class="muted">{$t("canvas.honestZoom")}</p>

  <div class="toolbar" role="toolbar" aria-label={$t("canvas.title")}>
    <button type="button" onclick={() => zoomStep(1 / 1.25)}>{$t("canvas.zoomOut")}</button>
    <span class="zoom-label">{Math.round(view.scale * 100)} %</span>
    <button type="button" onclick={() => zoomStep(1.25)}>{$t("canvas.zoomIn")}</button>
    <button type="button" onclick={fit}>{$t("canvas.fit")}</button>
    <button type="button" onclick={actualSize}>{$t("canvas.actualSize")}</button>
    <button type="button" disabled={!selected} onclick={zoomToSelection}>
      {$t("canvas.zoomSelection")}
    </button>
    <button type="button" disabled={historyTick >= 0 && !history.canUndo()} onclick={undo}>
      {$t("canvas.undo")}
    </button>
    <button type="button" disabled={historyTick >= 0 && !history.canRedo()} onclick={redo}>
      {$t("canvas.redo")}
    </button>
    <button
      type="button"
      class={mode === "free" ? "active" : ""}
      onclick={() => setMode("free")}
    >
      {$t("canvas.modeFree")}
    </button>
    <button
      type="button"
      class={mode === "bento" ? "active" : ""}
      onclick={() => setMode("bento")}
    >
      {$t("canvas.modeBento")}
    </button>
    <label class="check">
      <input type="checkbox" bind:checked={snapOn} />
      {$t("canvas.snap")}
    </label>
    <span class="muted">{$t("canvas.grid", { size: grid })}</span>
  </div>

  <div class="toolbar">
    <button type="button" onclick={() => addElement("window")}>{$t("canvas.addWindow")}</button>
    <button type="button" onclick={() => addElement("widget")}>{$t("canvas.addWidget")}</button>
    <button type="button" onclick={() => addElement("island")}>{$t("canvas.addIsland")}</button>
    <button type="button" disabled={!selected} onclick={duplicateSelected}>
      {$t("canvas.duplicate")}
    </button>
    <button type="button" disabled={!selected} onclick={toggleLock}>
      {$t("canvas.lock")}
    </button>
    <button type="button" disabled={!selected || selected.locked} onclick={removeSelected}>
      {$t("canvas.remove")}
    </button>
    <button type="button" onclick={resetSimulation}>{$t("canvas.reset")}</button>
    <span class="muted">
      {semantic === "overview"
        ? $t("canvas.semanticOverview")
        : semantic === "detail"
          ? $t("canvas.semanticDetail")
          : $t("canvas.semanticNormal")}
    </span>
  </div>

  <div
    class="viewport"
    bind:this={viewportEl}
    role="application"
    aria-label={$t("canvas.title")}
    onwheel={onWheel}
    onpointerdown={onPlateDown}
    onpointermove={onPointerMove}
    onpointerup={onPointerUp}
  >
    <div
      class="world"
      style="width:{PLATE_W}px;height:{PLATE_H}px;transform:translate({view.tx}px,{view.ty}px) scale({view.scale});"
    >
      {#each guides.x as gx (gx)}
        <div class="guide guide-x" style="left:{gx}px"></div>
      {/each}
      {#each guides.y as gy (gy)}
        <div class="guide guide-y" style="top:{gy}px"></div>
      {/each}
      {#each sorted as el (el.id)}
        <div
          class={[
            "element",
            `kind-${el.kind}`,
            el.id === selectedId && "selected",
            el.locked && "locked",
            el.kind === "island" && islandExpanded && "expanded",
          ]}
          role="button"
          tabindex="0"
          aria-label={el.label}
          style="left:{el.x}px;top:{el.y}px;width:{el.width}px;height:{el.height}px;z-index:{el.z};
            background:{glassStyle.background};backdrop-filter:{glassStyle.backdropFilter};
            -webkit-backdrop-filter:{glassStyle.backdropFilter};border-radius:{glassStyle.borderRadius};
            box-shadow:{glassStyle.boxShadow};color:{textColor};
            transition:width {resolved.motion.durationMs}ms {easing}, height {resolved.motion.durationMs}ms {easing};"
          onpointerdown={(e) => onElementDown(e, el)}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") selectedId = el.id;
          }}
        >
          <div class="element-head">
            <strong>{el.label}</strong>
            <span>{kindLabel(el.kind)}</span>
          </div>
          {#if semantic !== "overview"}
            <div class="element-body">
              {#if el.kind === "widget"}
                <span class="big-value">{clockText}</span>
              {:else if el.kind === "island"}
                <span>{islandExpanded ? "♪ ScarLiX — preview" : "♪"}</span>
              {:else if el.kind === "bar" || el.kind === "dock"}
                <span class="pills"><i></i><i></i><i></i><i></i></span>
              {:else}
                <span class="lines"><i></i><i></i><i></i></span>
              {/if}
              {#if semantic === "detail"}
                <small>{Math.round(el.width)}×{Math.round(el.height)} · z {el.z}</small>
              {/if}
            </div>
          {/if}
          {#if el.id === selectedId && !el.locked}
            <div
              class="resize-handle"
              role="presentation"
              onpointerdown={(e) => onElementDown(e, el, true)}
            ></div>
          {/if}
        </div>
      {/each}
    </div>

    <div class="minimap" aria-label={$t("canvas.minimap")}>
      {#each sorted as el (el.id)}
        <div
          class={["mini-element", el.id === selectedId && "selected"]}
          style="left:{(el.x / PLATE_W) * 100}%;top:{(el.y / PLATE_H) * 100}%;
            width:{(el.width / PLATE_W) * 100}%;height:{(el.height / PLATE_H) * 100}%;"
        ></div>
      {/each}
    </div>
  </div>

  <p class="muted">
    {selected
      ? $t("canvas.selected", { label: selected.label })
      : $t("canvas.noneSelected")}
  </p>
  <p class="muted">{$t("canvas.savedDraft")}</p>

  <div class="panels">
    <fieldset>
      <legend>{$t("canvas.glassTitle")}</legend>
      <label>
        {$t("canvas.glassPreset")}
        <select
          value={glass.preset}
          onchange={(e) => applyGlassPreset((e.currentTarget as HTMLSelectElement).value)}
        >
          <option value="milky">{$t("canvas.presetMilky")}</option>
          <option value="dark">{$t("canvas.presetDark")}</option>
          <option value="light-table">{$t("canvas.presetLightTable")}</option>
          <option value="custom">{$t("canvas.presetCustom")}</option>
        </select>
      </label>
      <label>
        {$t("canvas.opacity")} {glass.opacity.toFixed(2)}
        <input type="range" min="0" max="1" step="0.01" bind:value={glass.opacity} oninput={glassChanged} />
      </label>
      <label>
        {$t("canvas.blur")} {glass.blur}px
        <input type="range" min="0" max="64" step="1" bind:value={glass.blur} oninput={glassChanged} />
      </label>
      <label>
        {$t("canvas.tint")}
        <input type="color" bind:value={glass.tint} oninput={glassChanged} />
      </label>
      <label>
        {$t("canvas.tintStrength")} {glass.tintStrength.toFixed(2)}
        <input type="range" min="0" max="1" step="0.01" bind:value={glass.tintStrength} oninput={glassChanged} />
      </label>
      <label>
        {$t("canvas.rim")} {glass.rim.toFixed(2)}
        <input type="range" min="0" max="1" step="0.01" bind:value={glass.rim} oninput={glassChanged} />
      </label>
      <label>
        {$t("canvas.noise")} {glass.noise.toFixed(2)}
        <input type="range" min="0" max="1" step="0.01" bind:value={glass.noise} oninput={glassChanged} />
      </label>
      <label>
        {$t("canvas.glow")} {glass.glow.toFixed(2)}
        <input type="range" min="0" max="1" step="0.01" bind:value={glass.glow} oninput={glassChanged} />
      </label>
      <label>
        {$t("canvas.radius")} {glass.radius}px
        <input type="range" min="0" max="64" step="1" bind:value={glass.radius} oninput={glassChanged} />
      </label>
      <label>
        {$t("canvas.target")}
        <select
          value={blurSupported ? "blur" : "no-blur"}
          onchange={(e) =>
            (blurSupported = (e.currentTarget as HTMLSelectElement).value === "blur")}
        >
          <option value="blur">{$t("canvas.targetBlur")}</option>
          <option value="no-blur">{$t("canvas.targetNoBlur")}</option>
        </select>
      </label>
      {#if resolved.blurDegraded}
        <p class="status-warning">{$t("canvas.blurDegraded")}</p>
      {/if}
      <p>
        <strong>{$t("canvas.readability")}</strong><br />
        {$t("canvas.overLight", { ratio: readReport.overLight.toFixed(2) })}
        — {readReport.passesAaLight ? $t("canvas.aaPass") : $t("canvas.aaFail")}<br />
        {$t("canvas.overDark", { ratio: readReport.overDark.toFixed(2) })}
        — {readReport.passesAaDark ? $t("canvas.aaPass") : $t("canvas.aaFail")}
      </p>
    </fieldset>

    <fieldset>
      <legend>{$t("canvas.motionTitle")}</legend>
      <label>
        {$t("canvas.motionPreset")}
        <select
          value={motion.preset}
          onchange={(e) => applyMotionPreset((e.currentTarget as HTMLSelectElement).value)}
        >
          <option value="calm">{$t("canvas.motionCalm")}</option>
          <option value="spring">{$t("canvas.motionSpring")}</option>
          <option value="snappy">{$t("canvas.motionSnappy")}</option>
          <option value="none">{$t("canvas.motionNone")}</option>
        </select>
      </label>
      <label>
        {$t("canvas.duration", { ms: motion.durationMs })}
        <input type="range" min="0" max="2000" step="10" bind:value={motion.durationMs} />
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={motion.reducedMotion} />
        {$t("canvas.reducedMotion")}
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={motion.gamingFallback} />
        {$t("canvas.gamingFallback")}
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={gamingPreview} />
        {$t("canvas.gamingPreview")}
      </label>
      <button type="button" onclick={() => (islandExpanded = !islandExpanded)}>
        {$t("canvas.playMotion")}
      </button>
      {#if resolved.motionDisabled}
        <p class="status-warning">{$t("canvas.motionDisabled")}</p>
      {/if}
      <p class="muted"><code>{easing}</code></p>
    </fieldset>
  </div>
</section>

<style>
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: center;
    margin: 0.75rem 0;
  }
  .toolbar button.active {
    border-color: var(--studio-primary);
    color: var(--studio-primary);
  }
  .zoom-label {
    min-width: 4rem;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .check {
    display: inline-flex;
    gap: 0.4rem;
    align-items: center;
  }
  .viewport {
    position: relative;
    height: 560px;
    overflow: hidden;
    border-radius: 1rem;
    border: 1px solid var(--studio-border, #3a4152);
    background:
      radial-gradient(60rem 30rem at 20% 0%, rgba(94, 234, 212, 0.35), transparent 60%),
      radial-gradient(50rem 26rem at 90% 100%, rgba(167, 139, 250, 0.4), transparent 60%),
      linear-gradient(160deg, #16202b, #1d2735 55%, #141a24);
    touch-action: none;
    cursor: grab;
  }
  .viewport:active {
    cursor: grabbing;
  }
  .world {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    background-image:
      linear-gradient(rgba(255, 255, 255, 0.05) 1px, transparent 1px),
      linear-gradient(90deg, rgba(255, 255, 255, 0.05) 1px, transparent 1px);
    background-size: 80px 80px;
    outline: 1px solid rgba(255, 255, 255, 0.25);
  }
  .guide {
    position: absolute;
    background: #f472b6;
    z-index: 999;
    pointer-events: none;
  }
  .guide-x {
    top: 0;
    bottom: 0;
    width: 2px;
  }
  .guide-y {
    left: 0;
    right: 0;
    height: 2px;
  }
  .element {
    position: absolute;
    border: 1px solid rgba(255, 255, 255, 0.35);
    padding: 0.9rem 1.1rem;
    overflow: hidden;
    cursor: move;
    user-select: none;
    font-size: 1.05rem;
  }
  .element.selected {
    outline: 3px solid var(--studio-primary, #a78bfa);
    outline-offset: 2px;
  }
  .element.locked {
    cursor: not-allowed;
    opacity: 0.85;
  }
  .element.expanded {
    width: 520px !important;
    height: 120px !important;
  }
  .element-head {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    pointer-events: none;
  }
  .element-head span {
    opacity: 0.75;
    font-size: 0.95rem;
  }
  .element-body {
    margin-top: 0.8rem;
    pointer-events: none;
    display: grid;
    gap: 0.5rem;
  }
  .big-value {
    font-size: 2.2rem;
    white-space: nowrap;
    font-weight: 700;
  }
  .pills,
  .lines {
    display: flex;
    gap: 0.6rem;
  }
  .lines {
    flex-direction: column;
  }
  .pills i {
    width: 3.2rem;
    height: 1.4rem;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.35);
  }
  .lines i {
    height: 0.9rem;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.3);
  }
  .lines i:nth-child(2) {
    width: 75%;
  }
  .lines i:nth-child(3) {
    width: 55%;
  }
  .resize-handle {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 28px;
    height: 28px;
    cursor: nwse-resize;
    background: linear-gradient(135deg, transparent 55%, var(--studio-primary, #a78bfa) 55%);
    border-bottom-right-radius: inherit;
  }
  .minimap {
    position: absolute;
    right: 0.75rem;
    bottom: 0.75rem;
    width: 192px;
    height: 108px;
    border-radius: 0.6rem;
    border: 1px solid rgba(255, 255, 255, 0.4);
    background: rgba(10, 14, 20, 0.72);
    overflow: hidden;
    pointer-events: none;
  }
  .mini-element {
    position: absolute;
    border-radius: 2px;
    background: rgba(167, 139, 250, 0.75);
  }
  .mini-element.selected {
    background: #f472b6;
  }
  .panels {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(22rem, 100%), 1fr));
    gap: 1rem;
    margin-top: 1rem;
  }
  .panels fieldset {
    display: grid;
    gap: 0.7rem;
    align-content: start;
    border-radius: 0.8rem;
  }
  .panels label {
    display: grid;
    gap: 0.3rem;
  }
  .panels label.check {
    display: inline-flex;
  }
</style>
