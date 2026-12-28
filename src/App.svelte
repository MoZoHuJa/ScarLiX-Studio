<script lang="ts">
  import { locale, setLocale, t } from "./lib/i18n";
  import { onMount } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./lib/cssSafe";
  import {
    appGetEnvironment,
    isTauri,
    projectCreate,
    projectOpen,
    projectSave,
    sudpSampleManifest,
    sudpValidateManifest,
    themeGetTokenMetadata,
    themeSampleTokens,
    themeSpecializeVariant,
  } from "./lib/api";
  import type {
    CommandError,
    EnvironmentInfo,
    ProjectView,
    ThemeTokens,
    TokenMetadata,
    ValidationReport,
  } from "./lib/types";
  import ThemeStudio from "./lib/ThemeStudio.svelte";
  import PaletteStudio from "./lib/PaletteStudio.svelte";
  import AdapterManager from "./lib/AdapterManager.svelte";
  import ShellStudio from "./lib/ShellStudio.svelte";
  import RiceStudio from "./lib/RiceStudio.svelte";
  import CanvasStudio from "./lib/CanvasStudio.svelte";
  import MorphBlueprintStudio from "./lib/MorphBlueprintStudio.svelte";
  import WidgetSdkStudio from "./lib/WidgetSdkStudio.svelte";
  import TargetsStudio from "./lib/TargetsStudio.svelte";
  import KioskStudio from "./lib/KioskStudio.svelte";
  import SpatialStudio from "./lib/SpatialStudio.svelte";
  import CompanionStudio from "./lib/CompanionStudio.svelte";
  import ModeStudio from "./lib/ModeStudio.svelte";
  import DisplayDeck from "./lib/DisplayDeck.svelte";
  import ImportStudio from "./lib/ImportStudio.svelte";
  import AiAssistant from "./lib/AiAssistant.svelte";
  import PackageLibrary from "./lib/PackageLibrary.svelte";
  import CaptureStudio from "./lib/CaptureStudio.svelte";
  import Catalog from "./lib/Catalog.svelte";
  import Registry from "./lib/Registry.svelte";
  import ToolsStudio from "./lib/ToolsStudio.svelte";
  import type { CatalogEntry } from "./lib/types";

  type LoadState<T> =
    | { status: "loading" }
    | { status: "ready"; value: T }
    | { status: "error"; message: string };

  let environment = $state<LoadState<EnvironmentInfo>>({ status: "loading" });
  let tokens = $state<LoadState<ThemeTokens>>({ status: "loading" });
  let validation = $state<LoadState<ValidationReport>>({ status: "loading" });
  let tokenMetadata = $state<LoadState<TokenMetadata[]>>({ status: "loading" });
  const inDesktopShell = isTauri();

  // Widget/Plugin Studio (Milestone E) load lazily so Monaco stays
  // out of the initial bundle (guide section 3.1).
  let showWidgetStudio = $state(false);
  let showPluginStudio = $state(false);
  let pluginJson = $state("");

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") {
      const issues = (err.issues ?? [])
        .map((i) => `${i.path}: ${i.message}`)
        .join("; ");
      return issues ? `${err.message} — ${issues}` : err.message;
    }
    return String(e);
  }

  // --- Project create/open/save + Theme Studio (Milestones B/C) ---
  interface RecentProject {
    path: string;
    name: string;
  }
  const RECENT_KEY = "scarlix-studio.recentProjects";
  let recent = $state<RecentProject[]>([]);
  let current = $state<ProjectView | null>(null);
  let draft = $state({ name: "", description: "", version: "" });
  let tokenDraft = $state<ThemeTokens | null>(null);
  let savedSnapshot = $state("");
  let projectBusy = $state(false);
  let projectError = $state("");
  let projectNotice = $state("");
  let newName = $state("");
  let newId = $state("");
  let newPath = $state("");
  let openPath = $state("");

  const dirty = $derived(
    current !== null &&
      JSON.stringify({ draft, tokenDraft }) !== savedSnapshot,
  );
  const draftManifest = $derived(
    current === null
      ? null
      : {
          ...current.manifest,
          project: {
            ...current.manifest.project,
            name: draft.name,
            description: draft.description || undefined,
            version: draft.version,
          },
        },
  );

  function loadRecent() {
    try {
      const raw = localStorage.getItem(RECENT_KEY);
      recent = raw ? (JSON.parse(raw) as RecentProject[]) : [];
    } catch {
      recent = [];
    }
  }

  function rememberProject(view: ProjectView) {
    recent = [
      { path: view.path, name: view.summary.name },
      ...recent.filter((r) => r.path !== view.path),
    ].slice(0, 8);
    try {
      localStorage.setItem(RECENT_KEY, JSON.stringify(recent));
    } catch {
      // Recent list is a convenience; failing to persist it is not an error.
    }
  }

  function adoptProject(view: ProjectView, notice: string) {
    current = view;
    draft = {
      name: view.manifest.project.name,
      description: view.manifest.project.description ?? "",
      version: view.manifest.project.version,
    };
    tokenDraft = view.tokens ? JSON.parse(JSON.stringify(view.tokens)) : null;
    savedSnapshot = JSON.stringify({ draft, tokenDraft });
    projectError = "";
    projectNotice = notice;
    rememberProject(view);
  }

  // Catalog try/revert (Milestone I3): trying restyles Studio from
  // the entry's tokens and writes nothing; revert restores the
  // exact previous draft, keep leaves the tokens as an unsaved draft.
  let trying = $state<{ name: string; previous: ThemeTokens | null } | null>(
    null,
  );
  function tryCatalogEntry(entry: CatalogEntry) {
    if (!entry.tokens) return;
    if (!trying) {
      trying = { name: entry.name, previous: tokenDraft };
    } else {
      trying = { ...trying, name: entry.name };
    }
    tokenDraft = JSON.parse(JSON.stringify(entry.tokens)) as ThemeTokens;
  }
  function revertTry() {
    if (!trying) return;
    tokenDraft = trying.previous;
    trying = null;
  }
  function keepTry() {
    trying = null;
  }

  // Dark/light quick switch (Milestone J3): atomic specialisation
  // in the backend, Studio restyles from the draft immediately.
  let variantBusy = $state(false);
  const draftVariant = $derived.by((): "dark" | "light" => {
    const hex = tokenDraft?.colors.background ?? "#10131c";
    const match = /^#([0-9a-f]{6})$/i.exec(hex);
    if (!match) return "dark";
    const n = parseInt(match[1], 16);
    const luminance =
      (0.2126 * ((n >> 16) & 255) + 0.7152 * ((n >> 8) & 255) + 0.0722 * (n & 255)) / 255;
    return luminance > 0.55 ? "light" : "dark";
  });
  async function toggleVariant() {
    if (!tokenDraft || variantBusy) return;
    variantBusy = true;
    try {
      tokenDraft = await themeSpecializeVariant(
        tokenDraft,
        draftVariant === "dark" ? "light" : "dark",
      );
    } catch (e) {
      projectError = errorMessage(e);
    } finally {
      variantBusy = false;
    }
  }

  async function runProjectAction(action: () => Promise<void>) {
    projectBusy = true;
    projectError = "";
    projectNotice = "";
    try {
      await action();
    } catch (e) {
      projectError = errorMessage(e);
    } finally {
      projectBusy = false;
    }
  }

  function createProject() {
    void runProjectAction(async () => {
      const view = await projectCreate(newPath.trim(), newName.trim(), newId.trim());
      adoptProject(view, $t("project.created", { name: view.summary.name, path: view.path }));
    });
  }

  function openProject(path: string) {
    void runProjectAction(async () => {
      const view = await projectOpen(path.trim());
      adoptProject(view, $t("project.opened", { name: view.summary.name }));
    });
  }

  function saveProject() {
    if (!current) return;
    const view = current;
    void runProjectAction(async () => {
      const manifest = {
        ...view.manifest,
        project: {
          ...view.manifest.project,
          name: draft.name,
          description: draft.description || undefined,
          version: draft.version,
        },
      };
      const saved = await projectSave(view.path, manifest, tokenDraft);
      adoptProject(saved, $t("project.saved"));
    });
  }

  // The Studio GUI themes itself from the active project tokens
  // (Milestone H redesign): the same token model users edit drives
  // the chrome, so the app demonstrates its own theming. Falls back
  // to the Midnight sample, then to CSS defaults.
  const studioStyle = $derived.by(() => {
    const t = tokenDraft ?? (tokens.status === "ready" ? tokens.value : null);
    if (!t) return "";
    const c = t.colors;
    return [
      `--studio-background: ${safeColor(c.background, "#10131c")}`,
      `--studio-surface: ${safeColor(c.surface, "#191e2b")}`,
      `--studio-surface-elevated: ${safeColor(c.surfaceElevated, "#242b3b")}`,
      `--studio-primary: ${safeColor(c.primary, "#9b87ff")}`,
      `--studio-secondary: ${safeColor(c.secondary, "#59d6d1")}`,
      `--studio-accent: ${safeColor(c.accent, "#f0b66a")}`,
      `--studio-text: ${safeColor(c.text, "#f1f1f8")}`,
      `--studio-text-muted: ${safeColor(c.textMuted, "#c3c9d8")}`,
      `--studio-border: ${safeColor(c.border, "#343c50")}`,
      `--studio-success: ${safeColor(c.success, "#63c995")}`,
      `--studio-warning: ${safeColor(c.warning, "#e8b75a")}`,
      `--studio-danger: ${safeColor(c.danger, "#e47783")}`,
      `--studio-radius: ${safeNumber(t.shape?.radiusLarge, 0, 128, 16)}px`,
      `--studio-radius-medium: ${safeNumber(t.shape?.radiusMedium, 0, 128, 10)}px`,
      `--studio-radius-small: ${safeNumber(t.shape?.radiusSmall, 0, 128, 6)}px`,
      `color-scheme: ${draftVariant}`,
    ].join("; ");
  });

  // --- Always-visible custom scrollbar for the main content ---
  // WebKitGTK ignores ::-webkit-scrollbar styling and renders a
  // thin auto-hiding GTK overlay scrollbar that is effectively
  // invisible on the dark theme (observed on hugox 2026-12-26,
  // twice). The native scrollbar is hidden in CSS and this rail
  // is drawn instead: always visible while content overflows,
  // draggable, and click-to-jump on the track.
  let layoutEl = $state<HTMLDivElement | undefined>(undefined);
  let scrollThumb = $state({ visible: false, top: 0, height: 100 });

  function updateScrollThumb() {
    const el = layoutEl;
    if (!el) return;
    const max = el.scrollHeight - el.clientHeight;
    if (max <= 1) {
      scrollThumb = { visible: false, top: 0, height: 100 };
      return;
    }
    const height = Math.max(6, (el.clientHeight / el.scrollHeight) * 100);
    const top = (el.scrollTop / max) * (100 - height);
    scrollThumb = { visible: true, top, height };
  }

  function scrollRailPointer(event: PointerEvent) {
    const el = layoutEl;
    const rail = event.currentTarget as HTMLElement;
    if (!el) return;
    const rect = rail.getBoundingClientRect();
    const ratio = (event.clientY - rect.top) / rect.height;
    const max = el.scrollHeight - el.clientHeight;
    const thumbRatio = scrollThumb.height / 100;
    el.scrollTop = Math.min(
      max,
      Math.max(0, ((ratio - thumbRatio / 2) / (1 - thumbRatio)) * max),
    );
  }

  function scrollThumbDrag(event: PointerEvent) {
    const el = layoutEl;
    const thumb = event.currentTarget as HTMLElement;
    if (!el) return;
    event.preventDefault();
    event.stopPropagation();
    thumb.setPointerCapture(event.pointerId);
    const startY = event.clientY;
    const startTop = el.scrollTop;
    const railHeight = thumb.parentElement?.clientHeight ?? el.clientHeight;
    const max = el.scrollHeight - el.clientHeight;
    const travel = railHeight * (1 - scrollThumb.height / 100);
    const move = (e: PointerEvent) => {
      if (travel > 0) {
        el.scrollTop = startTop + ((e.clientY - startY) / travel) * max;
      }
    };
    const up = () => {
      thumb.removeEventListener("pointermove", move);
      thumb.removeEventListener("pointerup", up);
      thumb.removeEventListener("pointercancel", up);
    };
    thumb.addEventListener("pointermove", move);
    thumb.addEventListener("pointerup", up);
    thumb.addEventListener("pointercancel", up);
  }

  onMount(() => {
    updateScrollThumb();
    const observer = new ResizeObserver(updateScrollThumb);
    if (layoutEl) {
      observer.observe(layoutEl);
      if (layoutEl.firstElementChild) {
        observer.observe(layoutEl.firstElementChild);
      }
      const content = layoutEl.querySelector(".content");
      if (content) observer.observe(content);
    }
    window.addEventListener("resize", updateScrollThumb);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", updateScrollThumb);
    };
  });

  onMount(async () => {
    loadRecent();
    try {
      environment = { status: "ready", value: await appGetEnvironment() };
    } catch (e) {
      environment = { status: "error", message: errorMessage(e) };
    }
    try {
      tokens = { status: "ready", value: await themeSampleTokens() };
    } catch (e) {
      tokens = { status: "error", message: errorMessage(e) };
    }
    try {
      tokenMetadata = { status: "ready", value: await themeGetTokenMetadata() };
    } catch (e) {
      tokenMetadata = { status: "error", message: errorMessage(e) };
    }
    try {
      const manifest = await sudpSampleManifest();
      validation = {
        status: "ready",
        value: await sudpValidateManifest(manifest),
      };
    } catch (e) {
      validation = { status: "error", message: errorMessage(e) };
    }
  });
</script>

<div class="shell" style={studioStyle}>
  <header class="topbar">
    <div class="brand">
      <span class="brand-mark" aria-hidden="true"></span>
      <div>
        <h1>ScarLiX Studio</h1>
        <p class="subtitle">
          {$t("app.subtitle")}
        </p>
      </div>
    </div>
    <div class="topbar-chips" aria-label={$t("app.sessionSummary")}>
      {#if environment.status === "ready"}
        <span class="chip">{environment.value.os} / {environment.value.arch}</span>
        <span class="chip">{environment.value.sessionType ?? $t("env.sessionUnknown")}</span>
        <span class="chip">v{environment.value.appVersion}</span>
      {/if}
      {#if current}
        <span class="chip chip-accent">{current.summary.name}</span>
      {/if}
      {#if tokenDraft}
        <button
          type="button"
          class="chip chip-button"
          disabled={!inDesktopShell || variantBusy}
          aria-label={$t("app.switchVariant")}
          onclick={() => void toggleVariant()}
        >
          {draftVariant === "dark" ? $t("app.darkToLight") : $t("app.lightToDark")}
        </button>
      {/if}
      <select
        class="chip chip-button"
        aria-label={$t("app.language")}
        value={$locale}
        onchange={(e) => setLocale(e.currentTarget.value)}
      >
        <option value="en">EN</option>
        <option value="sk">SK</option>
      </select>
      {#if dirty}<span class="chip chip-warning">{$t("app.unsaved")}</span>{/if}
    </div>
  </header>

  <div class="layout-wrap">
  <div class="layout" bind:this={layoutEl} onscroll={updateScrollThumb}>
    <nav class="rail" aria-label={$t("app.sections")}>
      <a href="#env-heading">{$t("nav.environment")}</a>
      <a href="#project-heading">{$t("nav.project")}</a>
      <a href="#theme-studio-heading">{$t("nav.themeStudio")}</a>
      <a href="#palette-studio-heading">{$t("nav.paletteVariants")}</a>
      <a href="#adapter-heading">{$t("nav.adapters")}</a>
      <a href="#capture-heading">{$t("nav.capture")}</a>
      <a href="#catalog-heading">{$t("nav.catalog")}</a>
      <a href="#registry-heading">{$t("nav.registry")}</a>
      <a href="#tools-heading">{$t("nav.tools")}</a>
      <a href="#rice-heading">{$t("nav.shellRice")}</a>
      <a href="#canvas-heading">{$t("nav.canvas")}</a>
      <a href="#morph-heading">{$t("nav.morph")}</a>
      <a href="#widget-sdk-heading">{$t("nav.widgetSdk")}</a>
      <a href="#targets-heading">{$t("nav.targets")}</a>
      <a href="#kiosk-heading">{$t("nav.kiosk")}</a>
      <a href="#spatial-heading">{$t("nav.spatial")}</a>
      <a href="#companion-heading">{$t("nav.companion")}</a>
      <a href="#studios-heading">{$t("nav.widgetPlugin")}</a>
      <a href="#palette-heading">{$t("nav.midnight")}</a>
    </nav>
    <main class="content">

  {#if !inDesktopShell}
    <p role="note">
      {$t("app.outsideShell")}
    </p>
  {/if}

  <section aria-labelledby="env-heading">
    <h2 id="env-heading">{$t("nav.environment")}</h2>
    {#if environment.status === "loading"}
      <p aria-live="polite">{$t("env.loading")}</p>
    {:else if environment.status === "error"}
      <p class="status-error" role="alert">
        {$t("env.unavailable", { message: environment.message })}
      </p>
    {:else}
      <dl class="env-grid">
        <div class="env-item">
          <dt>{$t("env.appVersion")}</dt>
          <dd>{environment.value.appVersion}</dd>
        </div>
        <div class="env-item">
          <dt>{$t("env.coreVersion")}</dt>
          <dd>{environment.value.coreVersion}</dd>
        </div>
        <div class="env-item">
          <dt>{$t("env.osArch")}</dt>
          <dd>{environment.value.os} / {environment.value.arch}</dd>
        </div>
        <div class="env-item">
          <dt>{$t("env.sessionType")}</dt>
          <dd>{environment.value.sessionType ?? $t("common.unknown")}</dd>
        </div>
        <div class="env-item">
          <dt>{$t("env.desktop")}</dt>
          <dd>{environment.value.currentDesktop ?? $t("common.unknown")}</dd>
        </div>
        <div class="env-item">
          <dt>{$t("env.waylandDisplay")}</dt>
          <dd>{environment.value.waylandDisplay ?? $t("common.none")}</dd>
        </div>
      </dl>
    {/if}
  </section>

  <section aria-labelledby="project-heading">
    <h2 id="project-heading">
      Project
      {#if dirty}<span class="dirty" aria-label={$t("app.unsavedChangesLabel")}>{$t("project.unsavedChanges")}</span>{/if}
    </h2>

    {#if projectError}
      <p class="status-error" role="alert">{projectError}</p>
    {/if}
    {#if projectNotice}
      <p class="status-ok" aria-live="polite">{projectNotice}</p>
    {/if}

    <form
      onsubmit={(e) => {
        e.preventDefault();
        createProject();
      }}
    >
      <h3>{$t("project.new")}</h3>
      <label>
        {$t("common.name")}
        <input bind:value={newName} required autocomplete="off" />
      </label>
      <label>
        {$t("project.idLabel")}
        <input bind:value={newId} required placeholder="org.example.my-theme" autocomplete="off" />
      </label>
      <label>
        {$t("project.dirLabel")}
        <input bind:value={newPath} required placeholder="~/projects/my-theme" autocomplete="off" />
      </label>
      <button type="submit" disabled={projectBusy || !inDesktopShell}>
        {projectBusy ? $t("common.working") : $t("project.create")}
      </button>
    </form>

    <form
      onsubmit={(e) => {
        e.preventDefault();
        openProject(openPath);
      }}
    >
      <h3>{$t("project.open")}</h3>
      <label>
        {$t("project.directory")}
        <input bind:value={openPath} required placeholder="~/projects/my-theme" autocomplete="off" />
      </label>
      <button type="submit" disabled={projectBusy || !inDesktopShell}>
        {projectBusy ? $t("common.working") : $t("project.open")}
      </button>
    </form>

    {#if recent.length > 0}
      <h3>{$t("project.recent")}</h3>
      <ul aria-label={$t("project.recent")}>
        {#each recent as item (item.path)}
          <li>
            <button
              type="button"
              disabled={projectBusy || !inDesktopShell}
              onclick={() => openProject(item.path)}
            >
              {item.name} — <code>{item.path}</code>
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if current}
      <h3>{$t("project.current")}</h3>
      <dl>
        <dt>{$t("common.path")}</dt>
        <dd><code>{current.path}</code></dd>
        <dt>{$t("common.id")}</dt>
        <dd><code>{current.summary.id}</code></dd>
        <dt>{$t("project.typeFormat")}</dt>
        <dd>{current.summary.type} / SUDP {current.summary.formatVersion}</dd>
        <dt>{$t("project.themeColors")}</dt>
        <dd>{current.summary.hasTheme ? current.summary.colorCount : $t("project.noTheme")}</dd>
      </dl>
      <form
        onsubmit={(e) => {
          e.preventDefault();
          saveProject();
        }}
      >
        <label>
          {$t("common.name")}
          <input bind:value={draft.name} required autocomplete="off" />
        </label>
        <label>
          {$t("common.description")}
          <input bind:value={draft.description} autocomplete="off" />
        </label>
        <label>
          {$t("common.version")}
          <input bind:value={draft.version} required autocomplete="off" />
        </label>
        <button type="submit" disabled={projectBusy || !dirty}>
          {projectBusy ? $t("common.saving") : $t("project.save")}
        </button>
        {#if dirty}<span aria-live="polite">{$t("project.youHaveUnsaved")}</span>{/if}
      </form>
    {/if}
  </section>

  {#if current && tokenDraft && draftManifest}
    {#if tokenMetadata.status === "loading"}
      <section aria-labelledby="theme-studio-loading">
        <h2 id="theme-studio-loading">{$t("nav.themeStudio")}</h2>
        <p aria-live="polite">{$t("app.loadingTokenMetadata")}</p>
      </section>
    {:else if tokenMetadata.status === "error"}
      <section aria-labelledby="theme-studio-error">
        <h2 id="theme-studio-error">{$t("nav.themeStudio")}</h2>
        <p class="status-error" role="alert">
          {$t("app.tokenMetadataUnavailable", { message: tokenMetadata.message })}
        </p>
      </section>
    {:else}
      <ThemeStudio
        bind:tokens={tokenDraft}
        metadata={tokenMetadata.value}
        manifest={draftManifest}
        {inDesktopShell}
        referenceTokens={tokens.status === "ready" ? tokens.value : null}
      />
    {/if}
  {/if}

  {#if current && tokenDraft && draftManifest}
    <PaletteStudio bind:tokens={tokenDraft} manifest={draftManifest} {inDesktopShell} />
  {/if}

  <AdapterManager
    manifest={draftManifest}
    tokens={tokenDraft}
    {inDesktopShell}
  />

  <ShellStudio tokens={tokenDraft} {inDesktopShell} />

  <RiceStudio tokens={tokenDraft} manifest={draftManifest} {inDesktopShell} />

  <CanvasStudio />

  <MorphBlueprintStudio />

  <WidgetSdkStudio {inDesktopShell} />

  <TargetsStudio {inDesktopShell} />

  <KioskStudio />

  <SpatialStudio />

  <CompanionStudio />

  <ModeStudio {inDesktopShell} />

  <DisplayDeck {inDesktopShell} />

  <ImportStudio
    {inDesktopShell}
    onUseTokens={(tokens) => {
      tokenDraft = tokens;
    }}
  />

  <AiAssistant
    tokens={tokenDraft}
    {inDesktopShell}
    onApplyTokens={(tokens) => {
      tokenDraft = tokens;
    }}
  />

  <CaptureStudio
    profileTokens={tokenDraft}
    {inDesktopShell}
    onSnapshot={(view) => adoptProject(view, $t("project.capturedOpened", { name: view.summary.name }))}
    onUseCaptured={(tokens) => {
      tokenDraft = tokens;
    }}
  />

  <Catalog
    {inDesktopShell}
    currentTokens={tokenDraft ?? (tokens.status === "ready" ? tokens.value : null)}
    defaultSources={recent.map((r) => r.path)}
    tryingName={trying?.name ?? null}
    onTry={tryCatalogEntry}
    onRevert={revertTry}
    onKeep={keepTry}
  />

  <Registry {inDesktopShell} />

  <ToolsStudio tokens={tokenDraft} {inDesktopShell} />

  <PackageLibrary projectPath={current?.path ?? null} {inDesktopShell} />

  <section aria-labelledby="studios-heading">
    <h2 id="studios-heading">{$t("app.widgetPluginStudio")}</h2>
    <p class="muted">
      {$t("app.editorsOnDemand")}
    </p>
    <button
      type="button"
      aria-expanded={showWidgetStudio}
      onclick={() => (showWidgetStudio = !showWidgetStudio)}
    >
      {$t(showWidgetStudio ? "app.hideWidgetStudio" : "app.openWidgetStudio")}
    </button>
    <button
      type="button"
      aria-expanded={showPluginStudio}
      onclick={() => (showPluginStudio = !showPluginStudio)}
    >
      {$t(showPluginStudio ? "app.hidePluginStudio" : "app.openPluginStudio")}
    </button>
  </section>

  {#if showPluginStudio}
    {#await import("./lib/PluginStudio.svelte")}
      <p aria-live="polite">{$t("app.loadingPluginStudio")}</p>
    {:then { default: PluginStudio }}
      <PluginStudio {inDesktopShell} bind:pluginJson />
    {:catch e}
      <p class="status-error" role="alert">
        {$t("app.pluginLoadFailed", { message: errorMessage(e) })}
      </p>
    {/await}
  {/if}

  {#if showWidgetStudio}
    {#await import("./lib/WidgetStudio.svelte")}
      <p aria-live="polite">{$t("app.loadingWidgetStudio")}</p>
    {:then { default: WidgetStudio }}
      <WidgetStudio {inDesktopShell} {pluginJson} tokens={tokenDraft} />
    {:catch e}
      <p class="status-error" role="alert">
        {$t("app.widgetLoadFailed", { message: errorMessage(e) })}
      </p>
    {/await}
  {/if}

  <section aria-labelledby="palette-heading">
    <h2 id="palette-heading">{$t("app.sampleTheme")}</h2>
    {#if tokens.status === "loading"}
      <p aria-live="polite">{$t("app.loadingSampleTokens")}</p>
    {:else if tokens.status === "error"}
      <p class="status-error" role="alert">
        {$t("app.sampleTokensUnavailable", { message: tokens.message })}
      </p>
    {:else}
      <ul class="palette" aria-label={$t("app.midnightPalette")}>
        {#each Object.entries(tokens.value.colors) as [name, hex] (name)}
          <li class="swatch">
            <div
              class="swatch-color"
              style="background-color: {safeColor(hex)}"
              role="img"
              aria-label={$t("common.colorLabel", { name, hex })}
            ></div>
            <div class="swatch-label">{name} <code>{hex}</code></div>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section aria-labelledby="validation-heading">
    <h2 id="validation-heading">{$t("app.sampleValidation")}</h2>
    {#if validation.status === "loading"}
      <p aria-live="polite">{$t("app.validatingSample")}</p>
    {:else if validation.status === "error"}
      <p class="status-error" role="alert">
        {$t("app.validationUnavailable", { message: validation.message })}
      </p>
    {:else if validation.value.valid}
      <p class="status-ok" aria-live="polite">
        {$t("app.sampleValid")}
      </p>
    {:else}
      <p class="status-error" role="alert">{$t("app.sampleInvalid")}</p>
      <ul>
        {#each validation.value.errors as issue (issue.path + issue.message)}
          <li><code>{issue.path}</code>: {issue.message}</li>
        {/each}
      </ul>
    {/if}
  </section>
    </main>
  </div>
  {#if scrollThumb.visible}
    <!-- Decorative duplicate of native scrolling (wheel, keys and
         anchor links all still work); pointer handlers only. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="scroll-rail"
      aria-hidden="true"
      onpointerdown={scrollRailPointer}
    >
      <div
        class="scroll-thumb"
        style="top: {scrollThumb.top}%; height: {scrollThumb.height}%"
        onpointerdown={scrollThumbDrag}
      ></div>
    </div>
  {/if}
  </div>
</div>
