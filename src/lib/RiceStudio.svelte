<script lang="ts">
  import { t } from "./i18n";
  import { onDestroy, onMount, untrack } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import {
    fetchWeather,
    liveSystemData,
    riceApplyExport,
    riceCompositorInfo,
    riceCreateFromTemplate,
    riceDiff,
    riceImportDotfiles,
    ricePlanExport,
    riceTargetsInfo,
    riceTemplateList,
    riceValidate,
  } from "./api";
  import ApplyTransaction from "./ApplyTransaction.svelte";
  import PresetStudio from "./PresetStudio.svelte";
  import { conflictingBindIds, liveChipText, weatherConfig } from "./riceLogic.js";
  import type {
    BarItem,
    CommandError,
    ExportApplyReport,
    ExportPlan,
    ProjectManifest,
    RiceCompositorInfo,
    RiceKeybind,
    RiceImportReport,
    RiceProject,
    LiveSystemData,
    RiceTargetInfo,
    RiceTemplateInfo,
    RiceWindowRule,
    RiceWidget,
    ThemeTokens,
    TokenDiff,
    ValidationReport,
    WeatherReading,
    WidgetAnchor,
  } from "./types";

  interface Props {
    tokens: ThemeTokens | null;
    manifest: ProjectManifest | null;
    inDesktopShell: boolean;
  }
  let { tokens, manifest, inDesktopShell }: Props = $props();

  // Shell/Rice Studio (Milestones N/O). Everything here is a draft:
  // the live desktop changes only after an explicit export Apply
  // into a user-chosen directory (transactional, with undo/doctor).
  type Chapter =
    | "bar" | "desktop" | "lock" | "compositor" | "theme" | "system" | "preset" | "targets";
  type Lane = "start" | "center" | "end";

  const BAR_CATALOG: [string, string][] = [
    ["launcher", "Launcher"], ["wallpaper", "Wallpaper"], ["workspaces", "Workspaces"],
    ["clock", "Clock"], ["media", "Media"], ["tray", "Tray"],
    ["notifications", "Notifications"], ["clipboard", "Clipboard"],
    ["network", "Network"], ["bluetooth", "Bluetooth"], ["volume", "Volume"],
    ["brightness", "Brightness"], ["battery", "Battery"],
    ["control-center", "Control Center"], ["session", "Session"],
    ["active_window", "Active Window"], ["cpu", "CPU"], ["ram", "RAM"],
    ["temp", "Temperature"], ["weather", "Weather"], ["spacer", "Spacer"],
  ];
  const DESKTOP_CATALOG: [string, string][] = [
    ["clock", "Clock"], ["calendar", "Calendar"], ["weather", "Weather"],
    ["media_player", "Media Player"], ["sysmon", "System Monitor"],
    ["label", "Label"], ["welcome", "Welcome"], ["button", "Button"],
    ["volume", "Volume"], ["audio_visualizer", "Audio Visualizer"],
  ];
  const ANCHORS: WidgetAnchor[] = [
    "top-left", "top-center", "top-right",
    "center-left", "center", "center-right",
    "bottom-left", "bottom-center", "bottom-right",
  ];

  let templates = $state<RiceTemplateInfo[]>([]);
  let templateId = $state("scarlix-dev");
  let riceName = $state("ScarLiX Dev");
  let base = $state<RiceProject | null>(null);
  let draft = $state<RiceProject | null>(null);
  let chapter = $state<Chapter>("bar");
  let highlight = $state("");
  let validation = $state<ValidationReport | null>(null);
  let diff = $state<TokenDiff[]>([]);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");
  let addBarKind = $state("clock");
  let addWidgetKind = $state("clock");
  let dragItem = $state<{ lane: Lane; id: string } | null>(null);
  let dragWidget = $state<string | null>(null);
  let plateEl = $state<HTMLDivElement | null>(null);
  let destDir = $state("~/scarlix-rice-export");
  let target = $state("noctalia");
  let plan = $state<ExportPlan | null>(null);
  let approveOverwrite = $state(false);
  let applyReport = $state<ExportApplyReport | null>(null);
  let compositorInfo = $state<RiceCompositorInfo | null>(null);
  let targetsInfo = $state<RiceTargetInfo[]>([]);
  let importDir = $state("~/dotfiles");
  let importReport = $state<RiceImportReport | null>(null);
  let newChord = $state("Mod+Return");
  // Live preview data (point 12): polled from /proc + /sys via the
  // backend while this studio is open; weather only after an
  // explicit fetch click with configured coordinates.
  let live = $state<LiveSystemData | null>(null);
  let prevCpu = $state<{ total: number; idle: number } | null>(null);
  let nowTick = $state(new Date());
  let weatherReading = $state<WeatherReading | null>(null);
  let liveTimer: ReturnType<typeof setInterval> | null = null;

  async function pollLive() {
    nowTick = new Date();
    if (!inDesktopShell) return;
    try {
      const next = await liveSystemData();
      prevCpu = live?.cpu ?? null;
      live = next;
    } catch {
      // Preview degrades to labels; editing must not break.
    }
  }

  function chipText(item: BarItem): string {
    return (
      liveChipText(item.kind, live, prevCpu, nowTick, weatherReading) ??
      item.label
    );
  }

  function weatherItems(): BarItem[] {
    if (!draft) return [];
    const bar = draft.shell.bar;
    return (["start", "center", "end"] as Lane[]).flatMap((lane) =>
      bar[lane].filter((i) => i.kind === "weather"),
    );
  }

  function setWeatherSetting(item: BarItem, key: string, value: unknown) {
    item.settings = { ...(item.settings ?? {}), [key]: value };
    weatherReading = null;
    touch();
  }

  function toggleWeather(item: BarItem, enabled: boolean) {
    if (enabled) {
      item.settings = {
        weatherSource: "open-meteo",
        latitude: 48.1486,
        longitude: 17.1077,
        locationName: "Bratislava",
        ...(item.settings ?? {}),
      };
    } else {
      item.settings = {};
      weatherReading = null;
    }
    touch();
  }

  async function fetchWeatherNow(item: BarItem) {
    const config = weatherConfig(item.settings);
    if (!config) return;
    error = "";
    try {
      weatherReading = await fetchWeather(config.latitude, config.longitude);
    } catch (e) {
      error = errorMessage(e);
    }
  }
  let newAction = $state("close-window");

  const dirty = $derived(
    base !== null && draft !== null && JSON.stringify(base) !== JSON.stringify(draft),
  );
  const colors = $derived(draft?.theme.tokens.colors ?? tokens?.colors ?? {});
  const conflictIds = $derived(
    draft ? conflictingBindIds(draft.shell ? draft.compositor.keybinds : []) : new Set<string>(),
  );
  const needsApproval = $derived(
    plan?.files.some((f) => f.action === "replace") ?? false,
  );

  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void destDir;
    untrack(() => {
      if (plan) {
        plan = null;
        approveOverwrite = false;
      }
    });
  });
  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void target;
    untrack(() => {
      if (plan) {
        plan = null;
        approveOverwrite = false;
      }
    });
  });

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") {
      const list = (err.issues ?? []).map((i) => `${i.path}: ${i.message}`).join("; ");
      return list ? `${err.message} — ${list}` : err.message;
    }
    return String(e);
  }

  function clone<T>(value: T): T {
    return JSON.parse(JSON.stringify(value)) as T;
  }

  async function refreshChecks() {
    if (!draft || !base || !inDesktopShell) return;
    try {
      validation = await riceValidate(clone(draft));
      diff = await riceDiff(clone(base), clone(draft));
    } catch (e) {
      error = errorMessage(e);
    }
  }

  const featuredTemplates = $derived(templates.filter((template) => template.featured));

  function templateDescription(template: RiceTemplateInfo): string {
    const key = `rice.template.${template.id}.description`;
    const translated = $t(key);
    return translated === key ? template.description : translated;
  }

  function selectTemplate(template: RiceTemplateInfo) {
    templateId = template.id;
    riceName = template.name;
  }

  async function createDraft(selected?: RiceTemplateInfo) {
    if (selected) selectTemplate(selected);
    if (!tokens) {
      error = $t("rice.needsTokens");
      return;
    }
    busy = true;
    error = "";
    notice = "";
    plan = null;
    applyReport = null;
    try {
      const created = await riceCreateFromTemplate(selected?.id ?? templateId, selected?.name ?? riceName, clone(tokens));
      base = clone(created);
      draft = clone(created);
      notice = $t("rice.draftCreated", { name: created.name });
      await refreshChecks();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function revertDraft() {
    if (!base) return;
    draft = clone(base);
    plan = null;
    notice = $t("rice.draftReverted");
    void refreshChecks();
  }

  function setAutostart(value: string) {
    if (!draft) return;
    draft.compositor.autostartApps = value.split(",").map((v) => v.trim()).filter(Boolean);
    touch();
  }

  function touch() {
    plan = null;
    void refreshChecks();
  }

  // --- Bar lane editing (drag-and-drop + keyboard-friendly moves) ---
  function moveItem(from: Lane, id: string, to: Lane, beforeId: string | null) {
    if (!draft) return;
    const bar = draft.shell.bar;
    const index = bar[from].findIndex((i) => i.id === id);
    if (index < 0) return;
    const [item] = bar[from].splice(index, 1);
    const targetIndex = beforeId ? bar[to].findIndex((i) => i.id === beforeId) : -1;
    if (targetIndex >= 0) bar[to].splice(targetIndex, 0, item);
    else bar[to].push(item);
    touch();
  }

  function uniqueId(kind: string): string {
    const used = new Set<string>();
    if (draft) {
      for (const lane of ["start", "center", "end"] as Lane[]) {
        for (const item of draft.shell.bar[lane]) used.add(item.id);
      }
      for (const w of [...draft.shell.desktopWidgets, ...draft.shell.lockWidgets]) {
        used.add(w.id);
      }
      for (const b of draft.compositor.keybinds) used.add(b.id);
      for (const r of draft.compositor.windowRules) used.add(r.id);
    }
    let id = kind.replaceAll("_", "-");
    let n = 2;
    while (used.has(id)) id = `${kind.replaceAll("_", "-")}-${n++}`;
    return id;
  }

  function addBarItem() {
    if (!draft) return;
    const label = BAR_CATALOG.find(([k]) => k === addBarKind)?.[1] ?? addBarKind;
    draft.shell.bar.end.push({
      id: uniqueId(addBarKind),
      kind: addBarKind,
      label,
      enabled: true,
    });
    touch();
  }

  function removeBarItem(lane: Lane, id: string) {
    if (!draft) return;
    draft.shell.bar[lane] = draft.shell.bar[lane].filter((i) => i.id !== id);
    touch();
  }

  // --- Desktop/lock widget editing ---
  function widgetList(): RiceWidget[] {
    if (!draft) return [];
    return chapter === "lock" ? draft.shell.lockWidgets : draft.shell.desktopWidgets;
  }

  function addWidget() {
    if (!draft) return;
    const label = DESKTOP_CATALOG.find(([k]) => k === addWidgetKind)?.[1] ?? addWidgetKind;
    widgetList().push({
      id: uniqueId(addWidgetKind),
      kind: addWidgetKind,
      label,
      anchor: "center",
      cx: draft.plateWidth / 2,
      cy: draft.plateHeight / 2,
      boxWidth: 0,
      boxHeight: 0,
      rotationDegrees: 0,
      enabled: true,
      settings: addWidgetKind === "clock" ? { format: "{:%H:%M}" } : {},
    });
    touch();
  }

  function removeWidget(id: string) {
    if (!draft) return;
    if (chapter === "lock") {
      draft.shell.lockWidgets = draft.shell.lockWidgets.filter((w) => w.id !== id);
    } else {
      draft.shell.desktopWidgets = draft.shell.desktopWidgets.filter((w) => w.id !== id);
    }
    touch();
  }

  function anchorWidget(widget: RiceWidget, anchor: WidgetAnchor) {
    if (!draft) return;
    widget.anchor = anchor;
    const [fx, fy] = anchorFraction(anchor);
    const padX = 220;
    const padY = 140;
    widget.cx = Math.round(padX + fx * (draft.plateWidth - padX * 2));
    widget.cy = Math.round(padY + fy * (draft.plateHeight - padY * 2));
    touch();
  }

  function anchorFraction(anchor: WidgetAnchor): [number, number] {
    const [row, col] = anchor === "center" ? ["center", "center"] : anchor.split("-");
    const x = col === "left" ? 0 : col === "right" ? 1 : 0.5;
    const y = row === "top" ? 0 : row === "bottom" ? 1 : 0.5;
    return [x, y];
  }

  function platePointerMove(event: PointerEvent) {
    if (!draft || !dragWidget || !plateEl) return;
    const rect = plateEl.getBoundingClientRect();
    const widget = widgetList().find((w) => w.id === dragWidget);
    if (!widget) return;
    widget.cx = Math.round(
      Math.min(Math.max(((event.clientX - rect.left) / rect.width) * draft.plateWidth, 0), draft.plateWidth),
    );
    widget.cy = Math.round(
      Math.min(Math.max(((event.clientY - rect.top) / rect.height) * draft.plateHeight, 0), draft.plateHeight),
    );
  }

  function platePointerUp() {
    if (dragWidget) {
      dragWidget = null;
      touch();
    }
  }

  // --- Compositor chapter (Milestone P) ---
  function actionArgumentKind(actionId: string): string {
    return compositorInfo?.actions.find((a) => a.id === actionId)?.argument ?? "none";
  }

  function markUserBind(bind: RiceKeybind) {
    bind.origin = "user";
    touch();
  }

  function addKeybind() {
    if (!draft) return;
    const kind = actionArgumentKind(newAction);
    const bind: RiceKeybind = {
      id: uniqueId(newAction),
      chord: newChord.trim(),
      action: newAction,
      enabled: true,
      origin: "user",
    };
    if (kind === "app") bind.app = draft.apps.terminal ?? "alacritty";
    else if (kind === "workspace") bind.argument = "1";
    else if (kind === "percent") bind.argument = "+10%";
    else if (kind === "layout-direction") bind.argument = "next";
    draft.compositor.keybinds.push(bind);
    touch();
  }

  function removeKeybind(id: string) {
    if (!draft) return;
    draft.compositor.keybinds = draft.compositor.keybinds.filter((b) => b.id !== id);
    touch();
  }

  function addWindowRule() {
    if (!draft) return;
    const rule: RiceWindowRule = {
      id: uniqueId("window-rule"),
      label: "New window rule",
      matchAppId: "firefox$",
      openFloating: true,
      enabled: true,
    };
    draft.compositor.windowRules.push(rule);
    touch();
  }

  function removeWindowRule(id: string) {
    if (!draft) return;
    draft.compositor.windowRules = draft.compositor.windowRules.filter((r) => r.id !== id);
    touch();
  }

  function syncThemeTokens() {
    if (!draft || !tokens) return;
    draft.theme.tokens = clone(tokens);
    notice = $t("rice.themeSynced");
    touch();
  }

  async function planExport() {
    if (!draft) return;
    busy = true;
    error = "";
    applyReport = null;
    approveOverwrite = false;
    try {
      const effectiveManifest: ProjectManifest = manifest ?? {
        format: "SUDP",
        formatVersion: "1.0.0",
        project: {
          id: "org.example.my-rice",
          name: draft.name,
          version: "1.0.0",
          type: "rice",
        },
        targets: [{ adapterId: "scarlix.noctalia", required: true }],
        content: { theme: "theme/tokens.json", rice: "rice/rice.json" },
      };
      plan = await ricePlanExport(
        clone(effectiveManifest),
        clone(draft),
        destDir,
        target,
      );
    } catch (e) {
      error = errorMessage(e);
      plan = null;
    } finally {
      busy = false;
    }
  }

  async function applyExport() {
    if (!plan) return;
    busy = true;
    error = "";
    try {
      applyReport = await riceApplyExport(clone(plan), approveOverwrite);
      base = draft ? clone(draft) : base;
      notice = $t("rice.exportApplied");
      await refreshChecks();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  // --- Targets & import (Milestone R) ---
  async function importDotfiles() {
    if (!tokens) {
      error = $t("rice.importNeedsTokens");
      return;
    }
    busy = true;
    error = "";
    notice = "";
    try {
      importReport = await riceImportDotfiles(importDir, riceName, clone(tokens));
      base = clone(importReport.rice);
      draft = clone(importReport.rice);
      target = importReport.detectedTarget;
      plan = null;
      applyReport = null;
      notice = $t("rice.importedNotice", { name: importReport.rice.name, target: importReport.detectedTarget });
      await refreshChecks();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function chooseTarget(id: string) {
    target = id;
    if (draft && ["noctalia", "caelestia", "waybar", "quickshell", "dms"].includes(id)) {
      draft.shell.target = id;
      touch();
    } else if (draft && ["niri", "hyprland"].includes(id)) {
      draft.compositor.target = id;
      touch();
    } else {
      plan = null;
    }
  }

  onMount(async () => {
    void pollLive();
    liveTimer = setInterval(() => void pollLive(), 2000);
    if (!inDesktopShell) return;
    try {
      templates = await riceTemplateList();
      compositorInfo = await riceCompositorInfo();
      targetsInfo = await riceTargetsInfo();
    } catch (e) {
      error = errorMessage(e);
    }
  });

  onDestroy(() => {
    if (liveTimer) clearInterval(liveTimer);
  });
</script>

<section aria-labelledby="rice-heading" class="rice-studio">
  <div class="rice-head">
    <div>
      <h2 id="rice-heading"><span class="dot"></span>{$t("rice.title")}</h2>
      <p class="muted">
        {$t("rice.intro")}
      </p>
    </div>
    <div class="rice-create">
      <label>
        {$t("rice.template")}
        <select bind:value={templateId} disabled={!inDesktopShell || busy}>
          {#each templates as template (template.id)}
            <option value={template.id}>{template.name}</option>
          {/each}
        </select>
      </label>
      <label>
        {$t("common.name")}
        <input bind:value={riceName} disabled={!inDesktopShell || busy} />
      </label>
      <button class="primary" onclick={() => createDraft()} disabled={!inDesktopShell || busy || !tokens}>
        {$t("rice.newDraft")}
      </button>
    </div>
  </div>


  {#if featuredTemplates.length}
    <div class="featured-templates">
      <h3>{$t("rice.featuredTitle")}</h3>
      <p class="muted small">{$t("rice.featuredIntro")}</p>
      <div class="template-cards">
        {#each featuredTemplates as template (template.id)}
          <article class="template-card {templateId === template.id ? 'selected' : ''}">
            <button
              type="button"
              class="template-plate"
              aria-label={$t("rice.templatePreview", { name: template.name })}
              onclick={() => selectTemplate(template)}
              style="background: linear-gradient(140deg, {safeColor(template.seedColors[3], '#10131c')}, color-mix(in srgb, {safeColor(template.seedColors[0], '#7c6cff')} 38%, {safeColor(template.seedColors[3], '#10131c')}))"
            >
              <span class="template-bar pos-{template.barPosition}" style="background: color-mix(in srgb, {safeColor(template.seedColors[3], '#10131c')} 82%, transparent); border-color: {safeColor(template.seedColors[0], '#7c6cff')}">
                <i style="background: {safeColor(template.seedColors[0], '#7c6cff')}"></i>
                <b>{template.compositor}</b><span>{template.shell}</span><em>12:00</em>
              </span>
              <span class="template-window" style="border-color: {safeColor(template.seedColors[0], '#7c6cff')}">
                <i style="background: {safeColor(template.seedColors[1], '#39c2c9')}"></i>
                <i style="background: {safeColor(template.seedColors[2], '#f2b263')}"></i>
                <strong>{template.name}</strong>
              </span>
              <span class="template-swatches">
                {#each template.seedColors as color}<i style="background: {safeColor(color)}"></i>{/each}
              </span>
            </button>
            <h4>{template.name}</h4>
            <p class="muted small">{templateDescription(template)}</p>
            <ul class="template-highlights">
              {#each template.highlights as highlight}<li>{highlight}</li>{/each}
            </ul>
            <button class="primary" onclick={() => createDraft(template)} disabled={!inDesktopShell || busy || !tokens}>
              {$t("rice.useTemplate")}
            </button>
          </article>
        {/each}
      </div>
    </div>
  {/if}
  {#if templates.length && !featuredTemplates.some((t) => t.id === templateId)}
    <p class="muted small">
      {templates.find((t) => t.id === templateId)?.description ?? ""}
    </p>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if notice}<p class="notice">{notice}</p>{/if}
  {#if !inDesktopShell}
    <p class="muted">{$t("rice.needsShell")}</p>
  {:else if !draft}
    <p class="muted">{$t("rice.createToStart")}</p>
  {:else}
    <div class="rice-layout">
      <!-- Live plate -->
      <div class="plate-wrap">
        <div
          class="plate"
          bind:this={plateEl}
          role="application"
          aria-label={$t("rice.plateLabel")}
          style="background: linear-gradient(140deg, {safeColor(colors.background, '#10131c')}, {safeColor(colors.surface, '#191e2b')} 55%, color-mix(in srgb, {safeColor(colors.primary, '#9b87ff')} 34%, {safeColor(colors.background, '#10131c')})); border-radius: {safeNumber(draft.compositor.cornerRadius, 0, 128, 0)}px"
          onpointermove={platePointerMove}
          onpointerup={platePointerUp}
        >
          {#if draft.shell.bar.enabled}
            <div
              class="plate-bar pos-{draft.shell.bar.position} form-{draft.shell.bar.form} {highlight === 'bar' ? 'highlight' : ''}"
              style="--thickness: {safeNumber(draft.shell.bar.thickness, 0, 256, 32)}px; --margin-ends: {safeNumber(draft.shell.bar.marginEnds / 4, 0, 256, 0)}px; --margin-edge: {safeNumber(draft.shell.bar.marginEdge, 0, 256, 0)}px; --radius: {safeNumber(draft.shell.bar.radius, 0, 128, 0)}px; --opacity: {safeNumber(draft.shell.bar.backgroundOpacity, 0, 1, 1)}; background: color-mix(in srgb, {colors.surfaceElevated ?? colors.surface} calc(var(--opacity) * 100%), transparent); color: {safeColor(colors.text)}; border-color: {safeColor(colors.border)}"
            >
              {#each ["start", "center", "end"] as lane (lane)}
                <div class="lane lane-{lane}">
                  {#each draft.shell.bar[lane as Lane].filter((i) => i.enabled) as item (item.id)}
                    <span
                      class="bar-chip {draft.shell.bar.capsule ? 'capsule' : ''}"
                      style="gap: {safeNumber(draft.shell.bar.widgetSpacing, 0, 128, 0)}px"
                      title={item.kind}
                    >
                      <i style="background: {safeColor(colors.primary)}"></i>{chipText(item)}
                    </span>
                  {/each}
                </div>
              {/each}
            </div>
          {/if}

          {#each (chapter === "lock" ? draft.shell.lockWidgets : draft.shell.desktopWidgets).filter((w) => w.enabled) as widget (widget.id)}
            <button
              type="button"
              class="plate-widget {highlight === widget.id ? 'highlight' : ''}"
              style="left: {safeNumber((widget.cx / draft.plateWidth) * 100, 0, 100, 50)}%; top: {safeNumber((widget.cy / draft.plateHeight) * 100, 0, 100, 50)}%; transform: translate(-50%, -50%) rotate({safeNumber(widget.rotationDegrees, -360, 360, 0)}deg); background: color-mix(in srgb, {safeColor(colors.surface)} 86%, transparent); color: {safeColor(colors.text)}; border-color: {safeColor(colors.border)}"
              onpointerdown={() => (dragWidget = widget.id)}
              onmouseenter={() => (highlight = widget.id)}
              onmouseleave={() => (highlight = "")}
              title={$t("rice.dragToMove", { kind: widget.kind, anchor: widget.anchor })}
            >
              <strong>{widget.label}</strong>
              <small>{liveChipText(widget.kind, live, prevCpu, nowTick, weatherReading) ?? widget.kind}</small>
            </button>
          {/each}

          <div class="plate-window" style="border: {safeNumber(draft.compositor.borderWidth, 0, 32, 1)}px solid {safeColor(colors.primary)}; outline: {safeNumber(draft.compositor.focusRingWidth, 0, 32, 1)}px solid color-mix(in srgb, {safeColor(colors.primary)} 45%, transparent); border-radius: {safeNumber(draft.compositor.cornerRadius, 0, 128, 0)}px; background: color-mix(in srgb, {safeColor(colors.surface)} 78%, transparent); color: {safeColor(colors.textMuted)}">
            <span style="background: {safeColor(colors.secondary)}"></span>
            <span style="background: {safeColor(colors.accent)}"></span>
            <span style="background: {safeColor(colors.danger)}"></span>
            <em>{chapter === "lock" ? $t("rice.lockScreen") : $t("env.desktop")} · {draft.name}</em>
          </div>
        </div>

        <p class="muted small">{$t("rice.livePreview")}</p>
        <div class="plate-meta">
          <span class="chip">{$t("rice.shellChip", { target: draft.shell.target })}</span>
          <span class="chip">{$t("rice.compositorChip", { target: draft.compositor.target })}</span>
          <span class="chip">{$t("rice.themeChip", { variant: draft.theme.variant })}</span>
          {#if dirty}<span class="chip chip-warning">{$t("rice.draftChanged")}</span>{/if}
          {#if validation}
            <span class="chip {!validation.valid ? 'chip-warning' : ''}">
              {validation.valid ? $t("common.valid") : $t("rice.issuesCount", { count: validation.errors.length })}
            </span>
          {/if}
        </div>
        {#if validation && !validation.valid}
          <ul class="issues">
            {#each validation.errors as issue}
              <li>{issue.path}: {issue.message}</li>
            {/each}
          </ul>
        {/if}
        {#if diff.length}
          <details class="diff-box">
            <summary>{$t("rice.draftDiff", { count: diff.length })}</summary>
            <ul>
              {#each diff.slice(0, 24) as entry}
                <li><code>{entry.path}</code> {entry.change}</li>
              {/each}
            </ul>
          </details>
        {/if}
      </div>

      <!-- Chapters -->
      <div class="chapters">
        <nav class="chapter-tabs" aria-label={$t("rice.chaptersLabel")}>
          {#each ["bar", "desktop", "lock", "compositor", "theme", "system", "preset", "targets"] as id}
            <button
              class={chapter === id ? "active" : ""}
              onclick={() => (chapter = id as Chapter)}
              onmouseenter={() => (highlight = id === "bar" ? "bar" : "")}
              onmouseleave={() => (highlight = "")}
            >
              {$t(`rice.chapter.${id}`)}
            </button>
          {/each}
        </nav>

        {#if chapter === "bar"}
          <div class="grid-2">
            <label>{$t("display.position")}
              <select bind:value={draft.shell.bar.position} onchange={touch}>
                <option value="top">{$t("rice.top")}</option><option value="bottom">{$t("rice.bottom")}</option>
                <option value="left">{$t("rice.left")}</option><option value="right">{$t("rice.right")}</option>
              </select>
            </label>
            <label>{$t("rice.form")}
              <select bind:value={draft.shell.bar.form} onchange={touch}>
                <option value="strip">{$t("rice.strip")}</option><option value="floating">{$t("rice.floating")}</option>
                <option value="pills">{$t("rice.pills")}</option><option value="framed">{$t("rice.framed")}</option>
              </select>
            </label>
            <label>{$t("rice.thickness")} {safeNumber(draft.shell.bar.thickness, 0, 256, 32)}px
              <input type="range" min="16" max="80" step="1" bind:value={draft.shell.bar.thickness} onchange={touch} />
            </label>
            <label>{$t("rice.widgetSpacing")} {safeNumber(draft.shell.bar.widgetSpacing, 0, 128, 0)}px
              <input type="range" min="0" max="32" step="1" bind:value={draft.shell.bar.widgetSpacing} onchange={touch} />
            </label>
            <label>{$t("rice.marginEnds")} {draft.shell.bar.marginEnds}px
              <input type="range" min="0" max="600" step="4" bind:value={draft.shell.bar.marginEnds} onchange={touch} />
            </label>
            <label>{$t("rice.marginEdge")} {safeNumber(draft.shell.bar.marginEdge, 0, 256, 0)}px
              <input type="range" min="0" max="64" step="1" bind:value={draft.shell.bar.marginEdge} onchange={touch} />
            </label>
            <label>{$t("rice.radius")} {safeNumber(draft.shell.bar.radius, 0, 128, 0)}px
              <input type="range" min="0" max="40" step="1" bind:value={draft.shell.bar.radius} onchange={touch} />
            </label>
            <label>{$t("rice.opacity")} {safeNumber(draft.shell.bar.backgroundOpacity, 0, 1, 1)}
              <input type="range" min="0" max="1" step="0.02" bind:value={draft.shell.bar.backgroundOpacity} onchange={touch} />
            </label>
            <label class="check"><input type="checkbox" bind:checked={draft.shell.bar.enabled} onchange={touch} /> {$t("rice.barEnabled")}</label>
            <label class="check"><input type="checkbox" bind:checked={draft.shell.bar.capsule} onchange={touch} /> {$t("rice.capsules")}</label>
          </div>

          {#each ["start", "center", "end"] as lane (lane)}
            <h3 class="lane-title">{$t(`rice.lane.${lane}`)}</h3>
            <ul
              class="lane-list"
              ondragover={(e) => e.preventDefault()}
              ondrop={(e) => {
                e.preventDefault();
                if (dragItem) moveItem(dragItem.lane, dragItem.id, lane as Lane, null);
                dragItem = null;
              }}
            >
              {#each draft.shell.bar[lane as Lane] as item (item.id)}
                <li
                  draggable="true"
                  ondragstart={() => (dragItem = { lane: lane as Lane, id: item.id })}
                  ondragover={(e) => e.preventDefault()}
                  ondrop={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    if (dragItem) moveItem(dragItem.lane, dragItem.id, lane as Lane, item.id);
                    dragItem = null;
                  }}
                >
                  <span class="grip" aria-hidden="true">⠿</span>
                  <strong>{item.label}</strong>
                  <code>{item.kind}</code>
                  <label class="check"><input type="checkbox" bind:checked={item.enabled} onchange={touch} /> {$t("common.onLower")}</label>
                  <button onclick={() => moveItem(lane as Lane, item.id, lane === "start" ? "center" : "start", null)} title={$t("rice.moveLane")}>⇄</button>
                  <button onclick={() => removeBarItem(lane as Lane, item.id)} title={$t("common.remove")}>✕</button>
                </li>
              {/each}
              {#if draft.shell.bar[lane as Lane].length === 0}
                <li class="muted">{$t("rice.dropWidgets")}</li>
              {/if}
            </ul>
          {/each}
          <div class="row">
            <select bind:value={addBarKind} aria-label={$t("rice.barWidgetKind")}>
              {#each BAR_CATALOG as [kind]}<option value={kind}>{$t(`rice.bar.${kind}`)}</option>{/each}
            </select>
            <button onclick={addBarItem}>{$t("rice.addToEndLane")}</button>
          </div>
          {#each weatherItems() as item (item.id)}
            <div class="widget-card">
              <div class="row spread">
                <strong>{item.label}</strong><code>weather</code>
                <label class="check">
                  <input
                    type="checkbox"
                    checked={weatherConfig(item.settings) !== null}
                    onchange={(e) => toggleWeather(item, e.currentTarget.checked)}
                  />
                  {$t("rice.weather.optIn")}
                </label>
              </div>
              {#if weatherConfig(item.settings)}
                <div class="grid-2">
                  <label>{$t("rice.weather.latitude")}
                    <input
                      type="number" step="0.0001" min="-90" max="90"
                      value={weatherConfig(item.settings)?.latitude}
                      onchange={(e) => setWeatherSetting(item, "latitude", Number(e.currentTarget.value))}
                    />
                  </label>
                  <label>{$t("rice.weather.longitude")}
                    <input
                      type="number" step="0.0001" min="-180" max="180"
                      value={weatherConfig(item.settings)?.longitude}
                      onchange={(e) => setWeatherSetting(item, "longitude", Number(e.currentTarget.value))}
                    />
                  </label>
                  <label>{$t("rice.weather.locationName")}
                    <input
                      value={weatherConfig(item.settings)?.locationName ?? ""}
                      onchange={(e) => setWeatherSetting(item, "locationName", e.currentTarget.value)}
                    />
                  </label>
                </div>
                <p class="muted small">{$t("rice.weather.sourceNote")}</p>
                <button onclick={() => fetchWeatherNow(item)}>{$t("rice.weather.fetch")}</button>
                {#if weatherReading}
                  <span class="chip">{Math.round(weatherReading.temperatureC)}°C</span>
                {/if}
              {:else}
                <p class="muted small">{$t("rice.weather.notConfigured")}</p>
              {/if}
            </div>
          {/each}
        {:else if chapter === "desktop" || chapter === "lock"}
          <p class="muted small">{$t("rice.dragWidgets")}</p>
          {#each widgetList() as widget (widget.id)}
            <div
              class="widget-card {highlight === widget.id ? 'highlight' : ''}"
              onmouseenter={() => (highlight = widget.id)}
              onmouseleave={() => (highlight = "")}
              role="group"
              aria-label={widget.label}
            >
              <div class="row spread">
                <strong>{widget.label}</strong><code>{widget.kind}</code>
                <label class="check"><input type="checkbox" bind:checked={widget.enabled} onchange={touch} /> {$t("common.onLower")}</label>
                <button onclick={() => removeWidget(widget.id)}>{$t("common.remove")}</button>
              </div>
              <div class="anchor-grid" aria-label={$t("rice.anchorFor", { label: widget.label })}>
                {#each ANCHORS as anchor}
                  <button
                    class={widget.anchor === anchor ? "active" : ""}
                    onclick={() => anchorWidget(widget, anchor)}
                    title={anchor}
                  >·</button>
                {/each}
              </div>
              <div class="grid-2">
                <label>X {widget.cx}
                  <input type="range" min="0" max={draft.plateWidth} step="4" bind:value={widget.cx} onchange={touch} />
                </label>
                <label>Y {widget.cy}
                  <input type="range" min="0" max={draft.plateHeight} step="4" bind:value={widget.cy} onchange={touch} />
                </label>
                <label>{$t("display.rotation")} {safeNumber(widget.rotationDegrees, -360, 360, 0)}°
                  <input type="range" min="-45" max="45" step="1" bind:value={widget.rotationDegrees} onchange={touch} />
                </label>
              </div>
            </div>
          {/each}
          <div class="row">
            <select bind:value={addWidgetKind} aria-label={$t("rice.desktopWidgetKind")}>
              {#each DESKTOP_CATALOG as [kind]}<option value={kind}>{["clock", "volume"].includes(kind) ? $t(`rice.bar.${kind}`) : $t(`rice.desktop.${kind}`)}</option>{/each}
            </select>
            <button onclick={addWidget}>{$t("rice.addWidget")}</button>
          </div>
        {:else if chapter === "compositor"}
          <p class="muted small">
            {$t("rice.compositorIntro", {
              target: draft.compositor.target,
              version: compositorInfo?.testedNiriVersion ?? "",
            })}
          </p>
          <div class="grid-2">
            <label>{$t("rice.gaps")} {draft.compositor.gaps}px
              <input type="range" min="0" max="48" step="1" bind:value={draft.compositor.gaps} onchange={touch} />
            </label>
            <label>{$t("rice.border")} {safeNumber(draft.compositor.borderWidth, 0, 32, 1)}px
              <input type="range" min="0" max="8" step="1" bind:value={draft.compositor.borderWidth} onchange={touch} />
            </label>
            <label>{$t("rice.focusRing")} {safeNumber(draft.compositor.focusRingWidth, 0, 32, 1)}px
              <input type="range" min="0" max="12" step="1" bind:value={draft.compositor.focusRingWidth} onchange={touch} />
            </label>
            <label>{$t("rice.cornerRadius")} {safeNumber(draft.compositor.cornerRadius, 0, 128, 0)}px
              <input type="range" min="0" max="40" step="1" bind:value={draft.compositor.cornerRadius} onchange={touch} />
            </label>
            <label>{$t("rice.centerFocused")}
              <select bind:value={draft.compositor.centerFocusedColumn} onchange={touch}>
                <option value="never">{$t("rice.never")}</option>
                <option value="always">{$t("rice.always")}</option>
                <option value="on-overflow">{$t("rice.onOverflow")}</option>
              </select>
            </label>
            <label>{$t("rice.defaultColumnWidth")} {Math.round((draft.compositor.defaultColumnProportion ?? 0.5) * 100)}%
              <input type="range" min="0.1" max="1" step="0.05" bind:value={draft.compositor.defaultColumnProportion} onchange={touch} />
            </label>
            <label class="check"><input type="checkbox" bind:checked={draft.compositor.blur} onchange={touch} /> {$t("rice.blurIntent")}</label>
            <label>{$t("rice.compositorTarget")}
              <select bind:value={draft.compositor.target} onchange={touch}>
                <option value="niri">niri</option>
                <option value="hyprland">Hyprland</option>
              </select>
            </label>
            <label>{$t("rice.layout")}
              <select bind:value={draft.compositor.layout} onchange={touch}>
                <option value="dwindle">dwindle</option>
                <option value="master">master</option>
                <option value="scrolling">scrolling</option>
                <option value="monocle">monocle</option>
              </select>
            </label>
            <label class="check"><input type="checkbox" bind:checked={draft.compositor.animations} onchange={touch} /> {$t("rice.animations")}</label>
            <label class="check"><input type="checkbox" bind:checked={draft.compositor.gaming} onchange={touch} /> {$t("rice.gamingPreset")}</label>
            <label>{$t("rice.autostart")}
              <input value={(draft.compositor.autostartApps ?? []).join(", ")}
                onchange={(e) => setAutostart((e.target as HTMLInputElement).value)} />
            </label>
          </div>

          <h3 class="lane-title">{$t("shell.keybinds")}</h3>
          {#if conflictIds.size}
            <p class="error" role="alert">{$t("rice.keybindConflict")}</p>
          {/if}
          <div class="bind-table" role="table" aria-label={$t("shell.keybinds")}>
            {#each draft.compositor.keybinds as bind (bind.id)}
              <div class="bind-row {conflictIds.has(bind.id) ? 'conflict' : ''}" role="row">
                <input class="chord" bind:value={bind.chord} onchange={() => markUserBind(bind)} aria-label={$t("rice.chord")} />
                <select bind:value={bind.action} onchange={() => markUserBind(bind)} aria-label={$t("rice.action")}>
                  {#each compositorInfo?.actions ?? [{ id: bind.action, label: bind.action, argument: "none" }] as action (action.id)}
                    <option value={action.id}>{action.label}</option>
                  {/each}
                </select>
                {#if actionArgumentKind(bind.action) === "app"}
                  <input bind:value={bind.app} onchange={() => markUserBind(bind)} placeholder={$t("rice.appNamePlaceholder")} aria-label={$t("rice.applicationName")} />
                {:else if actionArgumentKind(bind.action) !== "none"}
                  <input bind:value={bind.argument} onchange={() => markUserBind(bind)} placeholder={$t("rice.argumentPlaceholder")} aria-label={$t("rice.argument")} />
                {/if}
                <span class="chip">{bind.origin}</span>
                <label class="check"><input type="checkbox" bind:checked={bind.enabled} onchange={touch} /> {$t("common.onLower")}</label>
                <button onclick={() => removeKeybind(bind.id)} title={$t("rice.removeBind")}>✕</button>
              </div>
            {/each}
          </div>
          <div class="row">
            <input bind:value={newChord} aria-label={$t("rice.newChord")} placeholder="Mod+Return" />
            <select bind:value={newAction} aria-label={$t("rice.newBindAction")}>
              {#each compositorInfo?.actions ?? [] as action (action.id)}
                <option value={action.id}>{action.label}</option>
              {/each}
            </select>
            <button onclick={addKeybind}>{$t("rice.addKeybind")}</button>
          </div>

          <h3 class="lane-title">{$t("rice.windowRules")}</h3>
          {#each draft.compositor.windowRules as rule (rule.id)}
            <div class="widget-card" role="group" aria-label={rule.label}>
              <div class="row spread">
                <input bind:value={rule.label} onchange={touch} aria-label={$t("rice.ruleLabel")} />
                <label class="check"><input type="checkbox" bind:checked={rule.enabled} onchange={touch} /> {$t("common.onLower")}</label>
                <button onclick={() => removeWindowRule(rule.id)}>{$t("common.remove")}</button>
              </div>
              <div class="grid-2">
                <label>{$t("rice.matchAppId")}
                  <input bind:value={rule.matchAppId} onchange={touch} placeholder="firefox$" />
                </label>
                <label>{$t("rice.matchTitle")}
                  <input bind:value={rule.matchTitle} onchange={touch} placeholder="^Picture-in-Picture$" />
                </label>
                <label>{$t("rice.openOnWorkspace")}
                  <input bind:value={rule.openOnWorkspace} onchange={touch} placeholder="chat" />
                </label>
                <label>{$t("rice.opacity")} {rule.opacity ?? "—"}
                  <input type="range" min="0" max="1" step="0.05" value={rule.opacity ?? 1}
                    oninput={(e) => { rule.opacity = Number((e.target as HTMLInputElement).value); }}
                    onchange={touch} />
                </label>
                <label class="check"><input type="checkbox" checked={rule.openFloating ?? false}
                  onchange={(e) => { rule.openFloating = (e.target as HTMLInputElement).checked; touch(); }} /> {$t("rice.openFloating")}</label>
                <label class="check"><input type="checkbox" checked={rule.openMaximized ?? false}
                  onchange={(e) => { rule.openMaximized = (e.target as HTMLInputElement).checked; touch(); }} /> {$t("rice.openMaximized")}</label>
                <label class="check"><input type="checkbox" checked={rule.openFullscreen ?? false}
                  onchange={(e) => { rule.openFullscreen = (e.target as HTMLInputElement).checked; touch(); }} /> {$t("rice.openFullscreen")}</label>
                <label class="check"><input type="checkbox" checked={rule.clipToGeometry ?? false}
                  onchange={(e) => { rule.clipToGeometry = (e.target as HTMLInputElement).checked; touch(); }} /> {$t("rice.clipToGeometry")}</label>
              </div>
            </div>
          {/each}
          <div class="row"><button onclick={addWindowRule}>{$t("rice.addWindowRule")}</button></div>

          {#if compositorInfo}
            <h3 class="lane-title">{$t("rice.capabilityMatrix")}</h3>
            <div class="cap-table" role="table" aria-label={$t("rice.capabilityMatrixLabel")}>
              <div class="cap-row cap-head" role="row">
                <span>{$t("rice.feature")}</span><span>niri {compositorInfo.testedNiriVersion}</span><span>Hyprland {compositorInfo.testedHyprlandVersion}</span><span>{$t("rice.other")}</span>
              </div>
              {#each compositorInfo.capabilities as cap (cap.feature)}
                <div class="cap-row" role="row" title={cap.note}>
                  <span>{cap.label}</span>
                  <span class="cap-{cap.niri}">{cap.niri}</span>
                  <span class="cap-{cap.hyprland}">{cap.hyprland}</span>
                  <span class="cap-{cap.other}">{cap.other}</span>
                </div>
              {/each}
            </div>
            <p class="muted small">
              {$t("rice.hyprlandUnknown", { version: compositorInfo.testedHyprlandVersion })}
            </p>
            <p class="muted small">
              {$t("rice.installManual", {
                from: compositorInfo.kdlPath,
                line: compositorInfo.includeLine,
              })}
              {$t("rice.neverEditsConfig")}
            </p>
          {/if}
        {:else if chapter === "theme"}
          <div class="swatches">
            {#each Object.entries(colors) as [name, value]}
              <span title="{name} {safeColor(value)}" style="background: {safeColor(value)}"></span>
            {/each}
          </div>
          <div class="grid-2">
            <label>{$t("catalog.variant")}
              <select bind:value={draft.theme.variant} onchange={touch}>
                <option value="both">{$t("preset.darkPlusLight")}</option>
                <option value="dark">{$t("palette.dark")}</option>
                <option value="light">{$t("palette.light")}</option>
              </select>
            </label>
            <label>{$t("rice.paletteName")}
              <input bind:value={draft.theme.paletteName} onchange={touch} />
            </label>
          </div>
          <button onclick={syncThemeTokens} disabled={!tokens}>
            {$t("rice.syncTokens")}
          </button>
          <p class="muted small">
            {$t("rice.oneSourceTruth")}
          </p>
        {:else if chapter === "targets"}
          <p class="muted small">
            {$t("rice.oneRiceManyShells")}
          </p>
          <ul class="target-list">
            {#each targetsInfo as info (info.id)}
              <li class={target === info.id ? "active" : ""}>
                <button onclick={() => chooseTarget(info.id)}>
                  <strong>{info.label}</strong>
                  <span class="chip status-{info.status}">{info.status}</span>
                </button>
                <p class="muted small">{info.note}</p>
              </li>
            {/each}
          </ul>
          <h3>{$t("rice.importExisting")}</h3>
          <p class="muted small">
            {$t("rice.importIntro")}
          </p>
          <div class="row">
            <label class="grow">{$t("import.dotfilesDirectory")}
              <input bind:value={importDir} disabled={!inDesktopShell || busy} />
            </label>
            <button onclick={importDotfiles} disabled={!inDesktopShell || busy || !tokens}>
              {$t("rice.importAsDraft")}
            </button>
          </div>
          {#if importReport}
            <ul class="finding-list">
              {#each importReport.findings as finding}
                <li>
                  <code>{finding.path}</code>
                  <span class="chip status-{finding.status}">{finding.status}</span>
                  <span class="muted small">{finding.message}</span>
                </li>
              {/each}
            </ul>
          {/if}
        {:else if chapter === "preset"}
          <PresetStudio
            {draft}
            tokens={draft.theme.tokens}
            {manifest}
            {inDesktopShell}
            onTry={(rice) => {
              base = clone(rice);
              draft = clone(rice);
              plan = null;
              notice = $t("rice.tryingPreset", { name: rice.name });
              void refreshChecks();
            }}
          />
        {:else}
          <div class="grid-2">
            <label>{$t("rice.terminalNameOnly")}
              <input bind:value={draft.apps.terminal} onchange={touch} placeholder="alacritty" />
            </label>
            <label>{$t("rice.launcherNameOnly")}
              <input bind:value={draft.apps.launcher} onchange={touch} placeholder="fuzzel" />
            </label>
            <label>{$t("rice.fontFamily")}
              <input bind:value={draft.apps.fontFamily} onchange={touch} placeholder="Inter" />
            </label>
          </div>
          <p class="muted small">
            {$t("rice.appNamesOnly")}
          </p>
        {/if}

        <div class="export-box">
          <h3>{$t("rice.exportDraft")}</h3>
          <div class="row">
            <label class="grow">{$t("rice.destination")}
              <input bind:value={destDir} />
            </label>
            <label>{$t("common.target")}
              <select value={target} onchange={(e) => chooseTarget((e.target as HTMLSelectElement).value)}>
                {#if targetsInfo.length}
                  {#each targetsInfo as info (info.id)}
                    <option value={info.id}>{info.label} — {info.status}</option>
                  {/each}
                {:else}
                  <option value="noctalia">Noctalia 5.8.0 (shell)</option>
                  <option value="niri">niri 26.04 (compositor)</option>
                  <option value="universal">{$t("rice.universalRice")}</option>
                {/if}
              </select>
            </label>
          </div>
          <div class="row">
            <button onclick={revertDraft} disabled={!dirty || busy}>{$t("rice.revertDraft")}</button>
            <button onclick={planExport} disabled={busy || validation?.valid === false}>
              {$t("common.planExport")}
            </button>
            {#if plan}
              <button class="primary apply" onclick={applyExport} disabled={busy || (needsApproval && !approveOverwrite)}>
                {$t("common.apply")}
              </button>
            {/if}
          </div>
          {#if plan}
            <ul class="plan-files">
              {#each plan.files as file}
                <li><code>{file.relativePath}</code> <span class="chip">{file.action}</span></li>
              {/each}
            </ul>
            {#each plan.warnings ?? [] as warning}
              <p class="muted small">{warning}</p>
            {/each}
            {#if needsApproval}
              <label class="check">
                <input type="checkbox" bind:checked={approveOverwrite} />
                {$t("preset.replaceFiles")}
              </label>
            {/if}
            <details>
              <summary>{$t("rice.generatedPreview")}</summary>
              <pre>{plan.files.find((f) => /\.(toml|kdl|jsonc|css|qml)$/.test(f.relativePath) || f.relativePath.endsWith("shell.json"))?.content ?? $t("rice.universalExportNote")}</pre>
            </details>
          {/if}
          {#if applyReport}
            <p class="notice">
              {$t("rice.wroteFiles", {
                count: applyReport.written.length,
                path: applyReport.destDir,
              })}
            </p>
            <ApplyTransaction
              destDir={applyReport.destDir}
              transactionId={applyReport.transactionId}
              backupDir={applyReport.backupDir}
              {inDesktopShell}
            />
          {/if}
        </div>
      </div>
    </div>
  {/if}
</section>

<style>
  .rice-studio { margin-top: 1rem; }
  .rice-head { display: flex; justify-content: space-between; gap: 1rem; flex-wrap: wrap; }
  .rice-create { display: flex; gap: 0.6rem; align-items: end; flex-wrap: wrap; }
  .dot { display: inline-block; width: 0.55rem; height: 0.55rem; border-radius: 50%; background: var(--studio-primary); margin-right: 0.5rem; }

  .featured-templates { margin-top: 1rem; }
  .featured-templates h3 { margin-bottom: 0.25rem; }
  .template-cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(17rem, 100%), 1fr)); gap: 0.9rem; margin-top: 0.7rem; }
  .template-card { display: grid; gap: 0.55rem; align-content: start; padding: 0.8rem; border: 1px solid var(--studio-border); border-radius: 18px; background: var(--studio-surface); }
  .template-card.selected { border-color: var(--studio-primary); box-shadow: 0 0 0 1px var(--studio-primary); }
  .template-card h4, .template-card p { margin: 0; }
  .template-plate { position: relative; aspect-ratio: 16 / 9; overflow: hidden; width: 100%; border: 1px solid var(--studio-border); border-radius: 14px; padding: 0; cursor: pointer; color: #f4f6ff; text-align: left; }
  .template-bar { position: absolute; left: 0.6rem; right: 0.6rem; display: flex; align-items: center; gap: 0.45rem; padding: 0.38rem 0.6rem; border: 1px solid; border-radius: 999px; font-size: 0.9rem; backdrop-filter: blur(10px); }
  .template-bar.pos-top { top: 0.6rem; }
  .template-bar.pos-bottom { bottom: 0.6rem; }
  .template-bar i, .template-window i { width: 0.55rem; height: 0.55rem; border-radius: 50%; display: inline-block; }
  .template-bar em { margin-left: auto; font-style: normal; }
  .template-window { position: absolute; left: 9%; top: 30%; width: 48%; min-height: 38%; padding: 0.65rem; border: 1px solid; border-radius: 12px; background: rgb(10 13 24 / 0.55); backdrop-filter: blur(8px); }
  .template-window strong { display: block; margin-top: 0.55rem; font-size: 0.95rem; }
  .template-swatches { position: absolute; right: 0.6rem; bottom: 0.6rem; display: flex; gap: 0.25rem; }
  .template-bar.pos-bottom ~ .template-swatches { bottom: auto; top: 0.6rem; }
  .template-swatches i { width: 1rem; height: 1rem; border-radius: 50%; border: 1px solid rgb(255 255 255 / 0.4); }
  .template-highlights { margin: 0; padding-left: 1.1rem; color: var(--studio-text-secondary); font-size: 0.95rem; }
  .rice-layout { display: grid; grid-template-columns: minmax(0, 1.25fr) minmax(min(320px, 100%), 1fr); gap: 1rem; margin-top: 0.8rem; }
  @media (max-width: 980px) { .rice-layout { grid-template-columns: minmax(0, 1fr); } }
  .plate { position: relative; aspect-ratio: 16 / 9; overflow: hidden; border: 1px solid var(--studio-border); box-shadow: 0 18px 50px rgb(0 0 0 / 0.28); touch-action: none; }
  .plate-bar { position: absolute; display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; border: 1px solid; backdrop-filter: blur(14px); padding: 0 0.7rem; z-index: 3; transition: box-shadow 0.15s ease; }
  .plate-bar.highlight { box-shadow: 0 0 0 2px var(--studio-primary); }
  .pos-top { top: var(--margin-edge); left: var(--margin-ends); right: var(--margin-ends); height: var(--thickness); border-radius: var(--radius); }
  .pos-bottom { bottom: var(--margin-edge); left: var(--margin-ends); right: var(--margin-ends); height: var(--thickness); border-radius: var(--radius); }
  .pos-left { left: var(--margin-edge); top: var(--margin-ends); bottom: var(--margin-ends); width: var(--thickness); border-radius: var(--radius); flex-direction: column; padding: 0.7rem 0; }
  .pos-right { right: var(--margin-edge); top: var(--margin-ends); bottom: var(--margin-ends); width: var(--thickness); border-radius: var(--radius); flex-direction: column; padding: 0.7rem 0; }
  .form-strip.pos-top, .form-strip.pos-bottom { left: 0; right: 0; border-radius: 0; }
  .lane { display: flex; align-items: center; gap: 0.35rem; min-width: 0; overflow: hidden; }
  .pos-left .lane, .pos-right .lane { flex-direction: column; }
  .lane-center { position: absolute; left: 50%; transform: translateX(-50%); }
  .pos-left .lane-center, .pos-right .lane-center { left: auto; top: 50%; transform: translateY(-50%); }
  .bar-chip { display: inline-flex; align-items: center; gap: 0.35rem; font-size: 0.9rem; white-space: nowrap; padding: 0.18rem 0.45rem; border-radius: 999px; }
  .bar-chip.capsule { background: color-mix(in srgb, var(--studio-surface-elevated) 72%, transparent); }
  .bar-chip i { width: 0.45rem; height: 0.45rem; border-radius: 50%; display: inline-block; }
  .plate-widget { position: absolute; z-index: 2; display: grid; gap: 0.1rem; min-width: 7rem; padding: 0.65rem 0.8rem; border: 1px solid; border-radius: 14px; backdrop-filter: blur(12px); cursor: grab; text-align: left; }
  .plate-widget:active { cursor: grabbing; }
  .plate-widget.highlight { box-shadow: 0 0 0 2px var(--studio-primary); }
  .plate-widget small { color: var(--studio-text-secondary); }
  .plate-window { position: absolute; left: 7%; bottom: 9%; width: 38%; min-height: 24%; border: 1px solid; border-radius: 14px; padding: 0.7rem; backdrop-filter: blur(10px); }
  .plate-window span { display: inline-block; width: 0.6rem; height: 0.6rem; border-radius: 50%; margin-right: 0.3rem; }
  .plate-window em { display: block; margin-top: 0.6rem; font-style: normal; font-size: 0.9rem; }
  .plate-meta { display: flex; gap: 0.4rem; flex-wrap: wrap; margin-top: 0.6rem; }
  .issues { color: var(--studio-danger); }
  .diff-box { margin-top: 0.5rem; }
  .chapters { min-width: 0; }
  .chapter-tabs { display: flex; gap: 0.35rem; flex-wrap: wrap; margin-bottom: 0.8rem; }
  .chapter-tabs button.active { background: var(--studio-primary); color: var(--studio-background); border-color: transparent; }
  .grid-2 { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 0.65rem; }
  .grid-2 label, .rice-create label { display: grid; gap: 0.3rem; font-size: 0.9rem; color: var(--studio-text-secondary); }
  .check { display: inline-flex !important; align-items: center; gap: 0.4rem; }
  .lane-title { text-transform: capitalize; margin: 0.9rem 0 0.35rem; font-size: 0.9rem; }
  .lane-list { list-style: none; margin: 0; padding: 0.35rem; border: 1px dashed var(--studio-border); border-radius: var(--studio-radius-medium); display: grid; gap: 0.3rem; min-height: 2.4rem; }
  .lane-list li { display: flex; align-items: center; gap: 0.55rem; padding: 0.4rem 0.55rem; border-radius: 8px; background: color-mix(in srgb, var(--studio-surface-elevated) 66%, transparent); }
  .lane-list code, .widget-card code { color: var(--studio-text-secondary); font-size: 0.9rem; }
  .grip { cursor: grab; color: var(--studio-text-secondary); }
  .row { display: flex; gap: 0.55rem; align-items: center; flex-wrap: wrap; margin-top: 0.65rem; }
  .row.spread { justify-content: space-between; }
  .grow { flex: 1; display: grid; gap: 0.3rem; }
  .widget-card { border: 1px solid var(--studio-border); border-radius: var(--studio-radius-medium); padding: 0.7rem; margin-bottom: 0.65rem; }
  .widget-card.highlight { border-color: var(--studio-primary); }
  .anchor-grid { display: grid; grid-template-columns: repeat(3, 2rem); gap: 0.25rem; margin: 0.55rem 0; }
  .anchor-grid button { height: 1.7rem; padding: 0; }
  .anchor-grid button.active { background: var(--studio-primary); color: var(--studio-background); }
  .swatches { display: flex; gap: 0.3rem; margin-bottom: 0.8rem; }
  .swatches span { flex: 1; height: 2.2rem; border-radius: 8px; border: 1px solid var(--studio-border); }
  .export-box { margin-top: 1rem; border-top: 1px solid var(--studio-border); padding-top: 0.8rem; }
  .apply { text-transform: uppercase; letter-spacing: 0.08em; padding-inline: 1.4rem; }
  .plan-files { list-style: none; padding: 0; display: grid; gap: 0.3rem; }
  pre { overflow: auto; max-height: 18rem; padding: 0.7rem; border-radius: 10px; background: color-mix(in srgb, var(--studio-background) 72%, transparent); font-size: 0.9rem; }
  .small { font-size: 0.9rem; }
  .bind-table { display: grid; gap: 0.35rem; }
  .bind-row { display: flex; gap: 0.45rem; align-items: center; flex-wrap: wrap; padding: 0.45rem 0.55rem; border: 1px solid var(--studio-border); border-radius: var(--studio-radius-medium); background: color-mix(in srgb, var(--studio-surface-elevated) 55%, transparent); }
  .bind-row.conflict { border-color: var(--studio-danger); box-shadow: 0 0 0 1px var(--studio-danger); }
  .bind-row .chord { width: 9.5rem; font-family: monospace; }
  .bind-row select { max-width: 15rem; }
  .cap-table { display: grid; gap: 0.25rem; font-size: 0.9rem; }
  .cap-row { display: grid; grid-template-columns: minmax(0, 1fr) 6.5rem 5.5rem 5rem; gap: 0.5rem; padding: 0.35rem 0.55rem; border-radius: 8px; background: color-mix(in srgb, var(--studio-surface-elevated) 45%, transparent); }
  .cap-head { font-weight: 600; color: var(--studio-text-secondary); background: transparent; }
  .target-list, .finding-list { list-style: none; margin: 0.6rem 0; padding: 0; display: grid; gap: 0.45rem; }
  .target-list li { border: 1px solid var(--studio-border); border-radius: var(--studio-radius-medium); padding: 0.6rem 0.7rem; background: color-mix(in srgb, var(--studio-surface-elevated) 45%, transparent); }
  .target-list li.active { border-color: var(--studio-primary); box-shadow: 0 0 0 1px var(--studio-primary); }
  .target-list button { display: flex; align-items: center; gap: 0.55rem; background: none; border: none; padding: 0; color: inherit; cursor: pointer; font: inherit; }
  .target-list p { margin: 0.35rem 0 0; }
  .finding-list li { display: flex; align-items: baseline; gap: 0.5rem; flex-wrap: wrap; }
  .status-supported, .status-imported { color: var(--studio-primary); }
  .status-partial { color: var(--studio-text-secondary); }
  .status-unknown, .status-skipped { color: var(--studio-danger); }
  .cap-supported { color: var(--studio-primary); }
  .cap-unsupported { color: var(--studio-danger); }
  .cap-unknown, .cap-partial { color: var(--studio-text-secondary); }
</style>
