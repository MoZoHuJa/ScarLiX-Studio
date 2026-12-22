<script lang="ts">
  import { onMount } from "svelte";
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
  import AdapterManager from "./lib/AdapterManager.svelte";
  import AiAssistant from "./lib/AiAssistant.svelte";
  import PackageLibrary from "./lib/PackageLibrary.svelte";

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
      adoptProject(view, `Project “${view.summary.name}” created at ${view.path}.`);
    });
  }

  function openProject(path: string) {
    void runProjectAction(async () => {
      const view = await projectOpen(path.trim());
      adoptProject(view, `Project “${view.summary.name}” opened.`);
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
      adoptProject(saved, "Project saved.");
    });
  }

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

<main>
  <h1>ScarLiX Studio</h1>
  <p class="subtitle">
    Desktop customization platform — universal SUDP projects, native output
    via adapters.
  </p>

  {#if !inDesktopShell}
    <p role="note">
      Running outside the Tauri desktop shell: backend diagnostics are
      unavailable in this preview.
    </p>
  {/if}

  <section aria-labelledby="env-heading">
    <h2 id="env-heading">Environment</h2>
    {#if environment.status === "loading"}
      <p aria-live="polite">Loading environment diagnostics…</p>
    {:else if environment.status === "error"}
      <p class="status-error" role="alert">
        Environment unavailable: {environment.message}
      </p>
    {:else}
      <dl>
        <dt>App version</dt>
        <dd>{environment.value.appVersion}</dd>
        <dt>Core version</dt>
        <dd>{environment.value.coreVersion}</dd>
        <dt>OS / arch</dt>
        <dd>{environment.value.os} / {environment.value.arch}</dd>
        <dt>Session type</dt>
        <dd>{environment.value.sessionType ?? "unknown"}</dd>
        <dt>Desktop</dt>
        <dd>{environment.value.currentDesktop ?? "unknown"}</dd>
        <dt>Wayland display</dt>
        <dd>{environment.value.waylandDisplay ?? "none"}</dd>
      </dl>
    {/if}
  </section>

  <section aria-labelledby="project-heading">
    <h2 id="project-heading">
      Project
      {#if dirty}<span class="dirty" aria-label="Unsaved changes">● unsaved changes</span>{/if}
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
      <h3>New project</h3>
      <label>
        Name
        <input bind:value={newName} required autocomplete="off" />
      </label>
      <label>
        Project id (reverse domain)
        <input bind:value={newId} required placeholder="org.example.my-theme" autocomplete="off" />
      </label>
      <label>
        Directory (must be empty or not exist yet)
        <input bind:value={newPath} required placeholder="~/projects/my-theme" autocomplete="off" />
      </label>
      <button type="submit" disabled={projectBusy || !inDesktopShell}>
        {projectBusy ? "Working…" : "Create project"}
      </button>
    </form>

    <form
      onsubmit={(e) => {
        e.preventDefault();
        openProject(openPath);
      }}
    >
      <h3>Open project</h3>
      <label>
        Project directory
        <input bind:value={openPath} required placeholder="~/projects/my-theme" autocomplete="off" />
      </label>
      <button type="submit" disabled={projectBusy || !inDesktopShell}>
        {projectBusy ? "Working…" : "Open project"}
      </button>
    </form>

    {#if recent.length > 0}
      <h3>Recent projects</h3>
      <ul aria-label="Recent projects">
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
      <h3>Current project</h3>
      <dl>
        <dt>Path</dt>
        <dd><code>{current.path}</code></dd>
        <dt>Id</dt>
        <dd><code>{current.summary.id}</code></dd>
        <dt>Type / format</dt>
        <dd>{current.summary.type} / SUDP {current.summary.formatVersion}</dd>
        <dt>Theme colors</dt>
        <dd>{current.summary.hasTheme ? current.summary.colorCount : "no theme"}</dd>
      </dl>
      <form
        onsubmit={(e) => {
          e.preventDefault();
          saveProject();
        }}
      >
        <label>
          Name
          <input bind:value={draft.name} required autocomplete="off" />
        </label>
        <label>
          Description
          <input bind:value={draft.description} autocomplete="off" />
        </label>
        <label>
          Version
          <input bind:value={draft.version} required autocomplete="off" />
        </label>
        <button type="submit" disabled={projectBusy || !dirty}>
          {projectBusy ? "Saving…" : "Save project"}
        </button>
        {#if dirty}<span aria-live="polite">You have unsaved changes.</span>{/if}
      </form>
    {/if}
  </section>

  {#if current && tokenDraft && draftManifest}
    {#if tokenMetadata.status === "loading"}
      <section aria-labelledby="theme-studio-loading">
        <h2 id="theme-studio-loading">Theme Studio</h2>
        <p aria-live="polite">Loading token metadata…</p>
      </section>
    {:else if tokenMetadata.status === "error"}
      <section aria-labelledby="theme-studio-error">
        <h2 id="theme-studio-error">Theme Studio</h2>
        <p class="status-error" role="alert">
          Token metadata unavailable: {tokenMetadata.message}
        </p>
      </section>
    {:else}
      <ThemeStudio
        bind:tokens={tokenDraft}
        metadata={tokenMetadata.value}
        manifest={draftManifest}
        {inDesktopShell}
      />
    {/if}
  {/if}

  <AdapterManager
    manifest={draftManifest}
    tokens={tokenDraft}
    {inDesktopShell}
  />

  <AiAssistant
    tokens={tokenDraft}
    {inDesktopShell}
    onApplyTokens={(tokens) => {
      tokenDraft = tokens;
    }}
  />

  <PackageLibrary projectPath={current?.path ?? null} {inDesktopShell} />

  <section aria-labelledby="studios-heading">
    <h2 id="studios-heading">Widget &amp; Plugin Studio</h2>
    <p class="muted">
      Editors load on demand (Monaco is not in the initial bundle). Plugin
      code is never executed, installed or enabled by Studio.
    </p>
    <button
      type="button"
      aria-expanded={showWidgetStudio}
      onclick={() => (showWidgetStudio = !showWidgetStudio)}
    >
      {showWidgetStudio ? "Hide" : "Open"} Widget Studio
    </button>
    <button
      type="button"
      aria-expanded={showPluginStudio}
      onclick={() => (showPluginStudio = !showPluginStudio)}
    >
      {showPluginStudio ? "Hide" : "Open"} Plugin Studio
    </button>
  </section>

  {#if showPluginStudio}
    {#await import("./lib/PluginStudio.svelte")}
      <p aria-live="polite">Loading Plugin Studio…</p>
    {:then { default: PluginStudio }}
      <PluginStudio {inDesktopShell} bind:pluginJson />
    {:catch e}
      <p class="status-error" role="alert">
        Plugin Studio failed to load: {errorMessage(e)}
      </p>
    {/await}
  {/if}

  {#if showWidgetStudio}
    {#await import("./lib/WidgetStudio.svelte")}
      <p aria-live="polite">Loading Widget Studio…</p>
    {:then { default: WidgetStudio }}
      <WidgetStudio {inDesktopShell} {pluginJson} />
    {:catch e}
      <p class="status-error" role="alert">
        Widget Studio failed to load: {errorMessage(e)}
      </p>
    {/await}
  {/if}

  <section aria-labelledby="palette-heading">
    <h2 id="palette-heading">Sample theme: Midnight</h2>
    {#if tokens.status === "loading"}
      <p aria-live="polite">Loading sample tokens…</p>
    {:else if tokens.status === "error"}
      <p class="status-error" role="alert">
        Sample tokens unavailable: {tokens.message}
      </p>
    {:else}
      <ul class="palette" aria-label="Midnight color palette">
        {#each Object.entries(tokens.value.colors) as [name, hex] (name)}
          <li class="swatch">
            <div
              class="swatch-color"
              style="background-color: {hex}"
              role="img"
              aria-label="{name} color {hex}"
            ></div>
            <div class="swatch-label">{name} <code>{hex}</code></div>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section aria-labelledby="validation-heading">
    <h2 id="validation-heading">Sample project validation</h2>
    {#if validation.status === "loading"}
      <p aria-live="polite">Validating sample SUDP manifest…</p>
    {:else if validation.status === "error"}
      <p class="status-error" role="alert">
        Validation unavailable: {validation.message}
      </p>
    {:else if validation.value.valid}
      <p class="status-ok" aria-live="polite">
        Midnight sample manifest is a valid SUDP project.
      </p>
    {:else}
      <p class="status-error" role="alert">Sample manifest is invalid:</p>
      <ul>
        {#each validation.value.errors as issue (issue.path + issue.message)}
          <li><code>{issue.path}</code>: {issue.message}</li>
        {/each}
      </ul>
    {/if}
  </section>
</main>
