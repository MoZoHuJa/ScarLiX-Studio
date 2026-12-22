<script lang="ts">
  import { onMount } from "svelte";
  import { permissionsList, pluginSample, pluginValidate } from "./api";
  import type { PermissionInfo, PluginManifest, ValidationReport } from "./types";
  import MonacoEditor from "./MonacoEditor.svelte";

  let {
    inDesktopShell,
    pluginJson = $bindable(""),
  }: { inDesktopShell: boolean; pluginJson?: string } = $props();

  let loadError = $state("");
  let validation = $state<ValidationReport | null>(null);
  let validating = $state(false);
  let permissions = $state<PermissionInfo[]>([]);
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
    <p class="muted">
      Permissions are a review aid in Studio. Noctalia's plugin.toml has no
      permission declarations — its plugins are trusted code — so the target
      does not enforce this list.
    </p>
  {/if}
</section>
