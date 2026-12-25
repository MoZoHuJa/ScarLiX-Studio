<script lang="ts">
  import { untrack } from "svelte";
  import {
    componentDiscard,
    componentInstallApply,
    componentInstallPlan,
    componentPromote,
    packageDoctor,
    packageRollbackApply,
    packageRollbackPlan,
    sourceBuildLockfile,
    sourceCheckLockfile,
    sourceListDefault,
    sourceReadCatalog,
    sourceRefresh,
  } from "./api";
  import type {
    CommandError,
    ComponentInstallPlan,
    InstallDoctorReport,
    LockfileCheck,
    PackageLockfile,
    PreStudioRollbackPlan,
    SourceCatalog,
    SourceDefinition,
    SourcePlugin,
  } from "./types";
  import ApplyTransaction from "./ApplyTransaction.svelte";

  interface Props {
    inDesktopShell: boolean;
    /** Library root shared with the package install/uninstall UI. */
    installRoot: string;
    /** Lockfile built here, embedded into the next package export. */
    onLockfile: (lockfile: PackageLockfile | null) => void;
  }
  let { inDesktopShell, installRoot, onLockfile }: Props = $props();

  // Source definition form. The built-in community source starts as
  // metadata only: nothing is fetched until "Refresh" is clicked
  // with the network checkbox ticked.
  let sourceId = $state("noctalia-community-plugins");
  let sourceName = $state("Noctalia Community Plugins");
  let sourceKind = $state<"git" | "local-directory">("git");
  let sourceLocation = $state(
    "https://github.com/noctalia-dev/community-plugins",
  );
  let channel = $state<"stable" | "rolling">("rolling");
  let cacheRoot = $state("~/.local/share/scarlix-studio/sources");
  let approveNetwork = $state(false);
  let catalog = $state<SourceCatalog | null>(null);
  let search = $state("");
  let selected = $state<Record<string, boolean>>({});
  let trustLevel = $state("try-then-promote");
  let componentPlan = $state<ComponentInstallPlan | null>(null);
  let approveComponentOverwrite = $state(false);
  let acknowledgeUnsandboxed = $state(false);
  let staged = $state<{ namespaceId: string; version: string } | null>(null);
  let lockfile = $state<PackageLockfile | null>(null);
  let lockfileCheck = $state<LockfileCheck | null>(null);
  let doctor = $state<InstallDoctorReport | null>(null);
  let rollbackPlan = $state<PreStudioRollbackPlan | null>(null);
  let approveRollbackModified = $state(false);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");
  let lastTransaction = $state<{
    installDir: string;
    transactionId: string | null;
    backupDir: string | null;
  } | null>(null);

  const source = $derived<SourceDefinition>({
    id: sourceId.trim(),
    name: sourceName.trim(),
    kind: sourceKind,
    location: sourceLocation.trim(),
    channel,
    builtIn: sourceId.trim() === "noctalia-community-plugins",
    description: null,
  });
  const localRoot = $derived(
    sourceKind === "local-directory"
      ? sourceLocation.trim()
      : `${cacheRoot.trim().replace(/\/$/, "")}/${sourceId.trim()}`,
  );
  const visiblePlugins = $derived(
    (catalog?.plugins ?? []).filter((plugin) => {
      const q = search.trim().toLowerCase();
      if (!q) return true;
      return [plugin.id, plugin.name, plugin.author ?? "", plugin.license ?? "", ...plugin.tags]
        .join(" ")
        .toLowerCase()
        .includes(q);
    }),
  );
  const selectedIds = $derived(
    Object.entries(selected)
      .filter(([, on]) => on)
      .map(([id]) => id),
  );

  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void cacheRoot;
    untrack(() => {
      if (componentPlan) {
        componentPlan = null;
        approveComponentOverwrite = false;
      }
    });
  });

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") {
      const issues = (err.issues ?? [])
        .map((i) => `${i.path}: ${i.message}`)
        .join("; ");
      const base = err.code ? `[${err.code}] ${err.message}` : err.message;
      return issues ? `${base} — ${issues}` : base;
    }
    return String(e);
  }

  async function run(action: () => Promise<void>) {
    busy = true;
    error = "";
    notice = "";
    try {
      await action();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function loadDefaultSource() {
    void run(async () => {
      const defaults = await sourceListDefault();
      const first = defaults[0];
      if (first) {
        sourceId = first.id;
        sourceName = first.name;
        sourceKind = first.kind;
        sourceLocation = first.location;
        channel = first.channel;
      }
      notice =
        "Built-in source definition loaded. It is metadata only — nothing has been downloaded.";
    });
  }

  function readCatalog() {
    void run(async () => {
      catalog = await sourceReadCatalog(source, localRoot);
      selected = {};
      componentPlan = null;
      notice = `Catalog read offline from ${catalog.root} (${catalog.plugins.length} plugins, ${catalog.readFrom}${catalog.commit ? `, commit ${catalog.commit.slice(0, 12)}…` : ", no git commit"}). Nothing was downloaded or executed.`;
    });
  }

  function refreshSource() {
    void run(async () => {
      const report = await sourceRefresh(source, cacheRoot.trim(), approveNetwork);
      notice = report.networkUsed
        ? `Source refreshed over the network into ${report.root} (${report.pluginCount} plugins${report.commit ? `, commit ${report.commit.slice(0, 12)}…` : ""}).`
        : `Local source read from ${report.root} (${report.pluginCount} plugins). No network used.`;
      approveNetwork = false;
      catalog = await sourceReadCatalog(source, localRoot);
    });
  }

  function planComponent(plugin: SourcePlugin) {
    if (!catalog) return;
    const currentCatalog = catalog;
    void run(async () => {
      componentPlan = await componentInstallPlan(
        source,
        currentCatalog,
        plugin.namespaceId,
        installRoot.trim(),
        trustLevel,
      );
      approveComponentOverwrite = false;
      acknowledgeUnsandboxed = false;
    });
  }

  function applyComponent() {
    if (!componentPlan) return;
    const plan = componentPlan;
    void run(async () => {
      const report = await componentInstallApply(
        plan,
        approveComponentOverwrite,
        acknowledgeUnsandboxed,
      );
      notice =
        report.state === "try"
          ? `${report.namespaceId} staged for inspection in ${report.installDir}. Nothing is enabled or executed — promote it explicitly, or discard it.`
          : `${report.namespaceId} installed into your Studio library (${report.installDir}). Studio did not enable it in Noctalia.`;
      if (report.state === "try") {
        staged = {
          namespaceId: report.namespaceId,
          version: plan.plugin.version ?? "0.0.0",
        };
      }
      lastTransaction = {
        installDir: report.installDir,
        transactionId: report.transactionId,
        backupDir: report.backupDir,
      };
      componentPlan = null;
    });
  }

  function promoteStaged() {
    if (!staged) return;
    const current = staged;
    void run(async () => {
      const report = await componentPromote(
        installRoot.trim(),
        current.namespaceId,
        current.version,
        approveComponentOverwrite,
        acknowledgeUnsandboxed,
      );
      notice = `${report.namespaceId} promoted into your Studio library (${report.installDir}). Enabling it in Noctalia is still your explicit step there.`;
      lastTransaction = {
        installDir: report.installDir,
        transactionId: report.transactionId,
        backupDir: report.backupDir,
      };
      staged = null;
    });
  }

  function discardStaged() {
    if (!staged) return;
    const current = staged;
    void run(async () => {
      const deleted = await componentDiscard(
        installRoot.trim(),
        current.namespaceId,
        current.version,
        false,
      );
      notice = `Staged ${current.namespaceId} discarded (${deleted.length} recorded files deleted).`;
      staged = null;
    });
  }

  function buildLockfile() {
    if (!catalog) return;
    const currentCatalog = catalog;
    void run(async () => {
      lockfile = await sourceBuildLockfile(
        source,
        currentCatalog,
        selectedIds,
        channel,
      );
      onLockfile(lockfile);
      lockfileCheck = await sourceCheckLockfile(lockfile, currentCatalog);
      notice = `Lockfile built: ${lockfile.components.length} component(s) pinned to exact commits on the ${lockfile.channel} channel. It will be embedded in the next package export.`;
    });
  }

  function runDoctor() {
    void run(async () => {
      doctor = await packageDoctor(installRoot.trim());
      notice = doctor.healthy
        ? "Doctor: every Studio-installed file matches its install record."
        : "Doctor: some installed files are missing or modified — see below.";
    });
  }

  function planRollback() {
    void run(async () => {
      rollbackPlan = await packageRollbackPlan(installRoot.trim());
      approveRollbackModified = false;
    });
  }

  function applyRollback() {
    if (!rollbackPlan) return;
    const plan = rollbackPlan;
    void run(async () => {
      const report = await packageRollbackApply(plan, approveRollbackModified);
      notice = `Rolled back to the pre-Studio state: ${report.removedComponents.length} component(s), ${report.deletedFiles} recorded files deleted. Unmanaged files and backups were left untouched.`;
      rollbackPlan = null;
      doctor = await packageDoctor(installRoot.trim());
    });
  }
</script>

<fieldset>
  <legend>Plugin sources, lockfile and trust</legend>
  <p class="muted">
    A source is a git repository or local directory with a
    <code>catalog.toml</code> index and one <code>plugin.toml</code> per
    plugin. The built-in community source is a definition only —
    Studio downloads nothing automatically. Refreshing is the only
    network step and needs your explicit approval; reading a catalog
    is offline. Installing copies files into your Studio library
    only: Studio never enables a plugin in Noctalia and never
    executes plugin code.
  </p>

  {#if error}
    <p class="status-error" role="alert">{error}</p>
  {/if}
  {#if notice}
    <p class="status-ok" aria-live="polite">{notice}</p>
  {/if}
  {#if lastTransaction}
    <ApplyTransaction
      destDir={lastTransaction.installDir}
      transactionId={lastTransaction.transactionId}
      backupDir={lastTransaction.backupDir}
      {inDesktopShell}
    />
  {/if}

  <div class="seed-inputs">
    <label>
      Source id
      <input bind:value={sourceId} autocomplete="off" spellcheck="false" />
    </label>
    <label>
      Source name
      <input bind:value={sourceName} autocomplete="off" />
    </label>
    <label>
      Kind
      <select bind:value={sourceKind}>
        <option value="git">git (HTTPS)</option>
        <option value="local-directory">local directory</option>
      </select>
    </label>
    <label>
      Channel
      <select bind:value={channel}>
        <option value="stable">stable — pinned commits</option>
        <option value="rolling">rolling — follow source head</option>
      </select>
    </label>
  </div>
  <label>
    {sourceKind === "git" ? "Git URL (HTTPS, no embedded credentials)" : "Local directory"}
    <input bind:value={sourceLocation} autocomplete="off" spellcheck="false" />
  </label>
  {#if sourceKind === "git"}
    <label>
      Source cache root
      <input bind:value={cacheRoot} autocomplete="off" spellcheck="false" />
    </label>
    <label class="approve">
      <input type="checkbox" bind:checked={approveNetwork} />
      <span>
        I explicitly approve downloading/updating this source over the
        network now (git clone/fetch into the cache above)
      </span>
    </label>
  {/if}
  <div class="preview-buttons">
    <button type="button" disabled={busy || !inDesktopShell} onclick={loadDefaultSource}>
      Load built-in source definition
    </button>
    <button
      type="button"
      disabled={busy || !inDesktopShell || (sourceKind === "git" && !approveNetwork)}
      onclick={refreshSource}
    >
      {sourceKind === "git" ? "Refresh source (network)" : "Read local source"}
    </button>
    <button type="button" disabled={busy || !inDesktopShell} onclick={readCatalog}>
      Read catalog offline
    </button>
  </div>
  <p class="muted">
    Catalog root: <code>{localRoot}</code>. Stable pins exact commits
    and only reports updates; rolling follows the source head, but
    every install still records the exact commit in the lockfile.
  </p>

  {#if catalog}
    {#each catalog.warnings as warning (warning)}
      <p class="status-warning" role="note">{warning}</p>
    {/each}
    <div class="catalog-filters">
      <label>
        Search plugins
        <input bind:value={search} placeholder="name, author, license, tag…" autocomplete="off" />
      </label>
      <label>
        Trust level for install
        <select bind:value={trustLevel}>
          <option value="try-then-promote">try-then-promote (inspect first)</option>
          <option value="native">native (trusted as-is)</option>
          <option value="sandboxed">sandboxed (data only — refused for code)</option>
        </select>
      </label>
    </div>

    <div class="source-grid" aria-label="Source plugins">
      {#each visiblePlugins as plugin (plugin.namespaceId)}
        <article class="source-card">
          <h3>
            {plugin.name}
            <span class="format-status">{plugin.version ?? "version unknown"}</span>
          </h3>
          <p class="muted catalog-meta">
            <code>{plugin.id}</code> → <code>{plugin.namespaceId}</code>
            {#if plugin.pluginApi !== null}· plugin_api {plugin.pluginApi}{/if}
          </p>
          {#if plugin.description}
            <p class="muted">{plugin.description}</p>
          {/if}
          <dl>
            <dt>Author</dt>
            <dd>{plugin.author ?? "unknown"}</dd>
            <dt>License (per plugin)</dt>
            <dd>
              {plugin.license ??
                "not declared — unknown, not assumed MIT"}
            </dd>
            <dt>Dependencies</dt>
            <dd>
              {plugin.dependencies.length
                ? plugin.dependencies.join(", ")
                : "none declared"}
            </dd>
            {#if plugin.tags.length}
              <dt>Tags</dt>
              <dd>{plugin.tags.join(", ")}</dd>
            {/if}
          </dl>
          {#each plugin.warnings as warning (warning)}
            <p class="status-warning catalog-warning" role="note">{warning}</p>
          {/each}
          <div class="catalog-actions">
            <label class="approve">
              <input
                type="checkbox"
                checked={selected[plugin.namespaceId] ?? false}
                onchange={(event) => {
                  selected = {
                    ...selected,
                    [plugin.namespaceId]: event.currentTarget.checked,
                  };
                }}
              />
              <span>Pin in lockfile</span>
            </label>
            <button
              type="button"
              disabled={busy || !inDesktopShell}
              onclick={() => planComponent(plugin)}
            >
              Plan install
            </button>
          </div>
        </article>
      {/each}
    </div>
    {#if visiblePlugins.length === 0}
      <p class="muted">No plugins match the search.</p>
    {/if}

    <div class="preview-buttons">
      <button
        type="button"
        disabled={busy || !inDesktopShell || selectedIds.length === 0 || !catalog.commit}
        onclick={buildLockfile}
      >
        Build lockfile from {selectedIds.length} selected
      </button>
    </div>
    {#if !catalog.commit}
      <p class="status-warning" role="note">
        This catalog has no exact git commit, so a lockfile cannot pin
        it. Refresh the source first.
      </p>
    {/if}
    {#if lockfile}
      <div class="import-card" aria-label="Lockfile">
        <h4>
          Lockfile — {lockfile.channel} channel,
          {lockfile.components.length} component(s)
        </h4>
        <ul>
          {#each lockfile.components as component (component.namespaceId)}
            <li>
              <code>{component.namespaceId}</code>
              {component.version ?? ""} @
              <code>{component.commit.slice(0, 12)}…</code>
              ({component.license ?? "license unknown"})
            </li>
          {/each}
        </ul>
        {#if lockfileCheck}
          <ul>
            {#each lockfileCheck.entries as entry (entry.namespaceId)}
              <li>
                <code>{entry.namespaceId}</code>: {entry.status} — {entry.detail}
              </li>
            {/each}
          </ul>
        {/if}
        <p class="muted">
          The lockfile is embedded in the next package export above.
          Updates are never automatic on either channel.
        </p>
      </div>
    {/if}
  {/if}

  {#if componentPlan}
    <div class="import-card" aria-label="Component install plan">
      <h4>
        Install plan — {componentPlan.plugin.name}
        ({componentPlan.trustLevel}, {componentPlan.state})
      </h4>
      <p>
        <code>{componentPlan.plugin.id}</code> →
        <code>{componentPlan.installDir}</code>
        {#if componentPlan.commit}
          at commit <code>{componentPlan.commit.slice(0, 12)}…</code>
        {/if}
      </p>
      <p class="muted">
        License: {componentPlan.plugin.license ?? "not declared (unknown)"}
        · Dependencies:
        {componentPlan.plugin.dependencies.length
          ? componentPlan.plugin.dependencies.join(", ")
          : "none declared"}
        · Sandbox available: {componentPlan.trust.sandboxAvailable
          ? "yes (data only)"
          : "no — code cannot be sandboxed by Studio"}
      </p>
      {#each componentPlan.warnings ?? [] as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
      <ul aria-label="Planned component files">
        {#each componentPlan.files as file (file.path)}
          <li><code>{file.path}</code>: {file.action} ({file.size} bytes)</li>
        {/each}
      </ul>
      {#if componentPlan.needsOverwriteApproval}
        <label class="approve">
          <input type="checkbox" bind:checked={approveComponentOverwrite} />
          <span>I approve replacing the existing installed files above</span>
        </label>
      {/if}
      {#if componentPlan.trustLevel === "native" && componentPlan.trust.hasCode}
        <label class="approve">
          <input type="checkbox" bind:checked={acknowledgeUnsandboxed} />
          <span>
            I understand this plugin is trusted, unsandboxed Luau code
            once I enable it in Noctalia, and I trust its author
          </span>
        </label>
      {/if}
      <button
        type="button"
        disabled={busy ||
          (componentPlan.needsOverwriteApproval &&
            !approveComponentOverwrite) ||
          (componentPlan.trustLevel === "native" &&
            componentPlan.trust.hasCode &&
            !acknowledgeUnsandboxed)}
        onclick={applyComponent}
      >
        {componentPlan.state === "try"
          ? "Stage for inspection (try)"
          : "Apply install into library"}
      </button>
    </div>
  {/if}

  {#if staged}
    <div class="try-banner" aria-label="Staged component">
      <span>
        <strong>{staged.namespaceId} {staged.version}</strong> is staged
        for inspection. Nothing is enabled or executed.
      </span>
      <label class="approve">
        <input type="checkbox" bind:checked={acknowledgeUnsandboxed} />
        <span>
          I understand promoting grants trust: unsandboxed Luau code
          once enabled in Noctalia
        </span>
      </label>
      <button type="button" disabled={busy || !acknowledgeUnsandboxed} onclick={promoteStaged}>
        Promote to library
      </button>
      <button type="button" disabled={busy} onclick={discardStaged}>
        Discard staged copy
      </button>
    </div>
  {/if}

  <h3>Doctor and rollback to the pre-Studio state</h3>
  <p class="muted">
    Doctor checks everything Studio installed under
    <code>{installRoot}</code> against its install records (read-only).
    Rollback removes exactly those recorded files — unmanaged files
    stay, and each removal is backed up by the transaction pipeline.
  </p>
  <div class="preview-buttons">
    <button type="button" disabled={busy || !inDesktopShell} onclick={runDoctor}>
      Run doctor
    </button>
    <button type="button" disabled={busy || !inDesktopShell} onclick={planRollback}>
      Plan pre-Studio rollback
    </button>
  </div>
  {#if doctor}
    <div aria-label="Install doctor report">
      {#each doctor.warnings as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
      <ul>
        {#each doctor.components as component (component.installDir)}
          <li>
            <code>{component.id} {component.version}</code>
            ({component.kind}{component.trustLevel
              ? `, ${component.trustLevel}`
              : ""}{component.state ? `, ${component.state}` : ""}) —
            {component.files.filter((f) => f.status === "ok").length}/{component
              .files.length} files ok
            {#each component.files.filter((f) => f.status !== "ok") as file (file.path)}
              <span class="status-warning">
                {file.path}: {file.status}
              </span>
            {/each}
          </li>
        {/each}
      </ul>
      {#if doctor.unmanaged.length}
        <p class="muted">
          Unmanaged (not installed by Studio, never touched):
          {doctor.unmanaged.join(", ")}
        </p>
      {/if}
    </div>
  {/if}
  {#if rollbackPlan}
    <div class="import-card" aria-label="Pre-Studio rollback plan">
      <h4>Rollback plan — {rollbackPlan.components.length} component(s)</h4>
      {#each rollbackPlan.warnings ?? [] as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
      <ul>
        {#each rollbackPlan.components as component (component.installDir)}
          <li>
            <code>{component.id} {component.version}</code> —
            {component.files.length} recorded files
          </li>
        {/each}
      </ul>
      {#if rollbackPlan.needsModifiedApproval}
        <label class="approve">
          <input type="checkbox" bind:checked={approveRollbackModified} />
          <span>I approve deleting files modified since install</span>
        </label>
      {/if}
      <button
        type="button"
        disabled={busy ||
          rollbackPlan.components.length === 0 ||
          (rollbackPlan.needsModifiedApproval && !approveRollbackModified)}
        onclick={applyRollback}
      >
        Apply rollback to pre-Studio state
      </button>
    </div>
  {/if}
</fieldset>
