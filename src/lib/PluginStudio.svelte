<script lang="ts">
  import { onMount } from "svelte";
  import {
    permissionsList,
    pluginReleaseChecklist,
    pluginSample,
    pluginValidate,
  } from "./api";
  import type {
    PermissionInfo,
    PluginManifest,
    ReleaseChecklist,
    ValidationReport,
  } from "./types";
  import MonacoEditor from "./MonacoEditor.svelte";

  let {
    inDesktopShell,
    pluginJson = $bindable(""),
  }: { inDesktopShell: boolean; pluginJson?: string } = $props();

  let loadError = $state("");
  let validation = $state<ValidationReport | null>(null);
  let validating = $state(false);
  let permissions = $state<PermissionInfo[]>([]);
  // Release checklist (Milestone H4): paste the release artifacts,
  // Studio checks version sync and review rules. Nothing is read
  // from disk, executed or installed.
  let releasePluginToml = $state("");
  let releaseCatalogToml = $state("");
  let releaseFiles = $state(
    "plugin.toml\nwidget.luau\nREADME.md\nthumbnail.webp\ntranslations/en.json",
  );
  let releaseEntry = $state("");
  let checklist = $state<ReleaseChecklist | null>(null);
  let checklistBusy = $state(false);
  let checklistError = $state("");

  async function runChecklist() {
    checklistBusy = true;
    checklistError = "";
    try {
      checklist = await pluginReleaseChecklist(pluginJson, {
        pluginToml: releasePluginToml.trim() || null,
        catalogToml: releaseCatalogToml.trim() || null,
        files: releaseFiles
          .split("\n")
          .map((f) => f.trim())
          .filter(Boolean),
        entryTexts: releaseEntry.trim()
          ? { "widget.luau": releaseEntry }
          : {},
      });
    } catch (e) {
      checklist = null;
      checklistError = errorMessage(e);
    } finally {
      checklistBusy = false;
    }
  }
  let debounce: ReturnType<typeof setTimeout> | undefined;

  const manifest = $derived.by((): PluginManifest | null => {
    try {
      return JSON.parse(pluginJson) as PluginManifest;
    } catch {
      return null;
    }
  });

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as { message?: string };
    return err?.message ?? String(e);
  }

  async function validate() {
    if (!inDesktopShell || !pluginJson.trim()) return;
    validating = true;
    try {
      validation = await pluginValidate(pluginJson);
    } catch (e) {
      validation = null;
      loadError = errorMessage(e);
    } finally {
      validating = false;
    }
  }

  function onEdit() {
    clearTimeout(debounce);
    debounce = setTimeout(() => void validate(), 400);
  }

  onMount(async () => {
    try {
      if (!pluginJson.trim()) {
        pluginJson = JSON.stringify(JSON.parse(await pluginSample()), null, 2);
      }
      await validate();
    } catch (e) {
      loadError = errorMessage(e);
    }
    try {
      permissions = await permissionsList();
    } catch {
      permissions = [];
    }
  });
</script>

<section aria-labelledby="plugin-studio-heading">
  <h2 id="plugin-studio-heading">Plugin Studio</h2>
  <p class="muted">
    Universal plugin manifest. A plugin is executable behavior — Studio only
    validates and translates the manifest; it never executes, installs or
    enables plugin code. The Noctalia scaffold export in Widget Studio uses
    this manifest.
  </p>

  {#if loadError}
    <p class="status-error" role="alert">Sample plugin unavailable: {loadError}</p>
  {:else}
    <MonacoEditor
      bind:value={pluginJson}
      language="json"
      ariaLabel="Plugin manifest JSON editor"
      onchange={onEdit}
    />
  {/if}

  {#if validating}
    <p aria-live="polite">Validating…</p>
  {:else if validation}
    {#if validation.valid}
      <p class="status-ok" aria-live="polite">Manifest is valid.</p>
    {:else}
      <p class="status-error" role="alert">Manifest diagnostics:</p>
      <ul>
        {#each validation.errors as issue (issue.path + issue.message)}
          <li><code>{issue.path}</code>: {issue.message}</li>
        {/each}
      </ul>
    {/if}
  {/if}

  {#if manifest}
    <h3>Summary</h3>
    <dl>
      <dt>Id</dt>
      <dd><code>{manifest.id}</code></dd>
      <dt>Runtime</dt>
      <dd>
        {manifest.runtime?.kind}
        {#if manifest.runtime?.apiConstraint}({manifest.runtime.apiConstraint}){/if}
      </dd>
      <dt>Entrypoint</dt>
      <dd><code>{manifest.entrypoint}</code></dd>
      <dt>Targets</dt>
      <dd>{(manifest.targets ?? []).join(", ")}</dd>
    </dl>

    <h3>Declared permissions</h3>
    {#if (manifest.permissions ?? []).length === 0}
      <p class="muted">None declared.</p>
    {:else}
      <ul>
        {#each manifest.permissions ?? [] as permission (permission)}
          <li>
            <code>{permission}</code>
            — {permissions.find((p) => p.id === permission)?.description ??
              "unknown permission"}
          </li>
        {/each}
      </ul>
    {/if}
    <h3>Release checklist</h3>
    <p class="muted">
      Community-source review rules as a checklist: version sync between
      plugin.toml and catalog.toml, thumbnail/README/translations,
      declared dependencies, no obfuscated or remotely-fetched code.
      Paste what you are about to release; Studio only checks text.
    </p>
    <label>
      plugin.toml
      <textarea bind:value={releasePluginToml} rows="6" spellcheck="false"
        placeholder={'id = "author/plugin"\nversion = "1.0.0"\nplugin_api = 3'}></textarea>
    </label>
    <label>
      catalog.toml (when releasing into a source)
      <textarea bind:value={releaseCatalogToml} rows="4" spellcheck="false"></textarea>
    </label>
    <label>
      Files in the plugin directory (one per line)
      <textarea bind:value={releaseFiles} rows="5" spellcheck="false"></textarea>
    </label>
    <label>
      Entry script text (optional, for the code review check)
      <textarea bind:value={releaseEntry} rows="4" spellcheck="false"></textarea>
    </label>
    <button
      type="button"
      class="btn-apply"
      disabled={checklistBusy || !inDesktopShell}
      onclick={() => void runChecklist()}
    >
      {checklistBusy ? "Checking…" : "Run release checklist"}
    </button>
    {#if checklistError}
      <p class="status-error" role="alert">{checklistError}</p>
    {/if}
    {#if checklist}
      <p aria-live="polite" class={checklist.ready ? "status-ok" : "status-error"}>
        {checklist.pluginId} {checklist.version} —
        {checklist.ready
          ? "no failing checks; review warnings before submitting."
          : "failing checks must be fixed before release."}
      </p>
      <ul class="checklist" aria-label="Release checklist results">
        {#each checklist.items as checkItem (checkItem.id)}
          <li class="check-{checkItem.status}">
            <strong>{checkItem.status}</strong> {checkItem.label}
            <span class="muted">— {checkItem.detail}</span>
          </li>
        {/each}
      </ul>
    {/if}

    <p class="muted">
      Permissions are a review aid in Studio. Noctalia's plugin.toml has no
      permission declarations — its plugins are trusted code — so the target
      does not enforce this list.
    </p>
  {/if}
</section>
