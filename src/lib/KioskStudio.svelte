<script lang="ts">
  import { t } from "./i18n";
  import {
    KIOSK_THEMES,
    defaultKioskLayer,
    planKioskExport,
    privacyManifest,
    validateKiosk,
  } from "./kioskLogic.js";

  // Milestone Z1: kiosk / companion deck editor for external
  // devices. Draft only: the portable layer carries registered
  // action ids, local payloads stay in this section and reach the
  // export preview solely for explicitly confirmed actions.
  // Studio opens no server; pairing belongs to PhoneBox.

  let layer = $state<any>(defaultKioskLayer());
  let selectedPageId = $state("shortcuts");
  let selectedDeviceId = $state("phone");
  let themeId = $state("violet");
  let bindings = $state<Record<string, string>>({
    "open-terminal": "alacritty",
    "open-browser": "firefox",
    "open-editor": "code",
    "open-files": "dolphin",
    "open-music": "spotify",
  });
  let confirmed = $state<Record<string, boolean>>({});
  let exportText = $state("");

  const page = $derived(
    layer.pages.find((p: any) => p.id === selectedPageId) ?? layer.pages[0],
  );
  const device = $derived(
    layer.devices.find((d: any) => d.id === selectedDeviceId) ?? layer.devices[0],
  );
  const theme = $derived(KIOSK_THEMES[themeId]);
  const errors = $derived(validateKiosk(layer));
  const privacy = $derived(privacyManifest(layer));
  const plan = $derived(
    planKioskExport(
      layer,
      theme,
      Object.entries(bindings).map(([actionId, payload]) => ({ actionId, payload })),
      Object.keys(confirmed).filter((id) => confirmed[id]),
    ),
  );

  let drag: { id: string; dx: number; dy: number } | null = null;

  function devicePointerDown(event: PointerEvent, id: string) {
    const target = layer.devices.find((d: any) => d.id === id);
    if (!target) return;
    selectedDeviceId = id;
    drag = { id, dx: event.clientX - target.canvasX / 4, dy: event.clientY - target.canvasY / 4 };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }
  function devicePointerMove(event: PointerEvent) {
    if (!drag) return;
    const target = layer.devices.find((d: any) => d.id === drag!.id);
    if (!target) return;
    target.canvasX = Math.max(0, Math.min(1600, (event.clientX - drag.dx) * 4));
    target.canvasY = Math.max(0, Math.min(900, (event.clientY - drag.dy) * 4));
    layer = { ...layer };
  }
  function devicePointerUp() {
    drag = null;
  }

  function addTile() {
    if (!page || page.tiles.length >= 12) return;
    const n = page.tiles.length + 1;
    page.tiles = [
      ...page.tiles,
      {
        id: `tile-${n}-${Date.now() % 100000}`,
        label: `Tile ${n}`,
        glyph: "bolt",
        tapActionId: "open-terminal",
        confirm: "none",
      },
    ];
    layer = { ...layer };
  }
  function removeTile(id: string) {
    page.tiles = page.tiles.filter((tile: any) => tile.id !== id);
    layer = { ...layer };
  }
  function showExport() {
    exportText = plan.files.map((f: any) => `--- ${f.path}\n${f.content}`).join("\n");
  }
  function downloadExport() {
    const blob = new Blob([plan.files[0]?.content ?? ""], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "dekko-config.json";
    a.click();
    URL.revokeObjectURL(url);
  }
</script>

<section aria-labelledby="kiosk-heading" class="kiosk-studio">
  <h2 id="kiosk-heading"><span class="dot"></span>{$t("kiosk.title")}</h2>
  <p class="muted">{$t("kiosk.intro")}</p>
  <p class="muted small">{$t("kiosk.honesty")}</p>

  <div class="kiosk-themes" role="group" aria-label={$t("kiosk.theme")}>
    {#each Object.entries(KIOSK_THEMES) as [id, th] (id)}
      <button
        type="button"
        class={{ active: themeId === id }}
        style="background:{th.background};color:{th.foreground};border-color:{th.accent}"
        onclick={() => (themeId = id)}
      >
        {$t(`kiosk.theme.${id}`)}
      </button>
    {/each}
  </div>

  <h3>{$t("kiosk.devices")}</h3>
  <div class="kiosk-canvas" aria-label={$t("kiosk.canvas")}>
    {#each layer.devices as d (d.id)}
      <button
        type="button"
        class={["kiosk-device", { active: selectedDeviceId === d.id }]}
        style="left:{d.canvasX / 4}px;top:{d.canvasY / 4}px;width:{Math.max(90, d.width / 6)}px;height:{Math.max(56, d.height / 6)}px;background:{theme.background};color:{theme.foreground};border-color:{theme.accent};border-radius:{theme.glassRadius / 2}px"
        onpointerdown={(e) => devicePointerDown(e, d.id)}
        onpointermove={devicePointerMove}
        onpointerup={devicePointerUp}
      >
        {d.label}<br /><small>{d.kind} · {d.width}×{d.height}</small>
      </button>
    {/each}
  </div>
  {#if device}
    <p class="muted small">
      {$t("kiosk.deviceInfo", {
        label: device.label,
        target: device.touchTargetPx,
        oled: device.oled ? $t("kiosk.yes") : $t("kiosk.no"),
      })}
    </p>
  {/if}

  <h3>{$t("kiosk.pages")}</h3>
  <div class="kiosk-pages" role="tablist" aria-label={$t("kiosk.pages")}>
    {#each layer.pages as p (p.id)}
      <button
        type="button"
        role="tab"
        aria-selected={selectedPageId === p.id}
        class={{ active: selectedPageId === p.id }}
        onclick={() => (selectedPageId = p.id)}
      >
        {p.name} <small>({p.template})</small>
      </button>
    {/each}
  </div>

  {#if page}
    <div
      class="kiosk-preview"
      style="background:{theme.background};color:{theme.foreground};border-color:{theme.accent};border-radius:{theme.glassRadius}px"
    >
      <strong>{page.name}</strong>
      {#if page.tiles.length === 0}
        <p class="muted small">{$t("kiosk.builtinPage")}</p>
      {:else}
        <div class="kiosk-grid">
          {#each page.tiles as tile (tile.id)}
            <div class="kiosk-tile" style="border-color:{theme.accent}">
              <span>{tile.label}</span>
              <small>{tile.tapActionId}</small>
              <button type="button" onclick={() => removeTile(tile.id)}>
                {$t("kiosk.removeTile")}
              </button>
            </div>
          {/each}
        </div>
        <button type="button" onclick={addTile}>{$t("kiosk.addTile")}</button>
      {/if}
      <label>
        <input type="checkbox" bind:checked={page.sensitive} />
        {$t("kiosk.sensitive")}
      </label>
      <label>
        <input type="checkbox" bind:checked={page.optIn} />
        {$t("kiosk.optIn")}
      </label>
      <label>
        <input type="checkbox" bind:checked={page.showOnLock} />
        {$t("kiosk.showOnLock")}
      </label>
    </div>
  {/if}

  <h3>{$t("kiosk.timeRules")}</h3>
  <label>
    <input type="checkbox" bind:checked={layer.timeRules.standbyOnLock} />
    {$t("kiosk.standbyOnLock")}
  </label>
  <label>
    {$t("kiosk.standbyIdle")}
    <input type="number" min="0" max="240" bind:value={layer.timeRules.standbyAfterIdleMinutes} />
  </label>
  <label>
    {$t("kiosk.darkAfter")}
    <input type="number" min="0" max="480" bind:value={layer.timeRules.darkAfterMinutes} />
  </label>
  <label>
    <input type="checkbox" bind:checked={layer.parts.musicLyrics} />
    {$t("kiosk.musicLyrics")}
  </label>
  <label>
    <input type="checkbox" bind:checked={layer.parts.tasks} />
    {$t("kiosk.tasksPart")}
  </label>
  <label>
    <input type="checkbox" bind:checked={layer.parts.meetings} />
    {$t("kiosk.meetingsPart")}
  </label>

  <h3>{$t("kiosk.actions")}</h3>
  <p class="muted small">{$t("kiosk.actionsIntro")}</p>
  {#each layer.actions as action (action.id)}
    <div class="kiosk-action">
      <span>{action.label} <small>({action.kind}{action.destructive ? ", !" : ""})</small></span>
      {#if action.kind !== "media" && action.kind !== "system"}
        <input
          aria-label={$t("kiosk.payload", { id: action.id })}
          bind:value={bindings[action.id]}
          placeholder={$t("kiosk.payloadPlaceholder")}
        />
        <label>
          <input type="checkbox" bind:checked={confirmed[action.id]} />
          {$t("kiosk.confirmPayload")}
        </label>
      {:else}
        <small class="muted">{$t("kiosk.controlsAction")}</small>
      {/if}
    </div>
  {/each}

  <h3>{$t("kiosk.pushValues")}</h3>
  <ul>
    {#each layer.pushValues as value (value.id)}
      <li>
        {value.label} · {value.valueType} · {value.sourceWidgetId} ·
        ≤{value.maxBytes} B · {$t("kiosk.stale", { seconds: value.staleAfterSeconds })}
      </li>
    {/each}
  </ul>

  <h3>{$t("kiosk.privacy")}</h3>
  <ul>
    {#each privacy as entry (entry.pageId)}
      <li>
        <strong>{entry.pageId}</strong>: {entry.shows.join(", ")}
        {#if entry.leavesHome.length}· {$t("kiosk.leavesHome")}: {entry.leavesHome.join(", ")}{/if}
        {#if entry.optIn.length}· {$t("kiosk.optIn")}: {entry.optIn.join(", ")}{/if}
      </li>
    {/each}
  </ul>

  {#if errors.length}
    <p class="error" role="alert">{$t("kiosk.invalid")}: {errors.join("; ")}</p>
  {/if}

  <div class="kiosk-export-actions">
    <button type="button" onclick={showExport}>{$t("kiosk.exportPreview")}</button>
    <button type="button" onclick={downloadExport} disabled={errors.length > 0}>
      {$t("kiosk.exportDownload")}
    </button>
  </div>
  <p class="muted small">
    {$t("kiosk.included", { list: plan.included.join(", ") || "—" })} ·
    {$t("kiosk.excluded", { list: plan.excluded.join(", ") || "—" })}
  </p>
  {#if plan.warnings.length}
    <ul class="muted small">
      {#each plan.warnings as warning (warning)}<li>{warning}</li>{/each}
    </ul>
  {/if}
  {#if exportText}
    <pre class="kiosk-export">{exportText}</pre>
  {/if}
</section>

<style>
  .kiosk-themes, .kiosk-pages, .kiosk-export-actions {
    display: flex; flex-wrap: wrap; gap: 0.5rem; margin: 0.5rem 0;
  }
  .kiosk-themes button.active, .kiosk-pages button.active {
    outline: 2px solid currentColor; outline-offset: 2px;
  }
  .kiosk-canvas {
    position: relative; height: 260px; overflow: hidden;
    border: 1px solid var(--border, #444); border-radius: 16px;
  }
  .kiosk-device {
    position: absolute; border: 2px solid; cursor: grab; touch-action: none;
    display: flex; flex-direction: column; align-items: center; justify-content: center;
  }
  .kiosk-device.active { outline: 2px solid currentColor; }
  .kiosk-preview { border: 2px solid; padding: 1rem; margin: 0.5rem 0; }
  .kiosk-grid {
    display: grid; grid-template-columns: repeat(auto-fill, minmax(min(120px, 100%), 1fr));
    gap: 0.5rem; margin: 0.5rem 0;
  }
  .kiosk-tile {
    border: 1px solid; border-radius: 14px; padding: 0.6rem;
    display: flex; flex-direction: column; gap: 0.25rem; min-height: 56px;
  }
  .kiosk-action {
    display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: center; margin: 0.35rem 0;
  }
  .kiosk-export { overflow: auto; max-height: 420px; white-space: pre-wrap; }
  label { display: inline-flex; gap: 0.35rem; align-items: center; margin: 0.25rem 0.75rem 0.25rem 0; }
</style>
