<script lang="ts">
  import { t } from "./i18n";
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
        $t("source.builtInLoaded");
    });
  }

  function readCatalog() {
    void run(async () => {
      catalog = await sourceReadCatalog(source, localRoot);
      selected = {};
      componentPlan = null;
      notice = $t("source.catalogReadNotice", { path: catalog.root, count: catalog.plugins.length, readFrom: catalog.readFrom, commit: catalog.commit ? $t("source.commitSuffix", { commit: catalog.commit.slice(0, 12) }) : $t("source.noGitCommitSuffix") });
    });
  }

  function refreshSource() {
    void run(async () => {
      const report = await sourceRefresh(source, cacheRoot.trim(), approveNetwork);
      notice = report.networkUsed
        ? $t("source.refreshedNotice", { path: report.root, count: report.pluginCount, commit: report.commit ? $t("source.commitSuffix", { commit: report.commit.slice(0, 12) }) : "" })
        : $t("source.localReadNotice", { path: report.root, count: report.pluginCount });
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
          ? $t("source.stagedNotice", { id: report.namespaceId, path: report.installDir })
          : $t("source.installedNotice", { id: report.namespaceId, path: report.installDir });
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
      notice = $t("source.promotedNotice", { id: report.namespaceId, path: report.installDir });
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
      notice = $t("source.discardedNotice", { id: current.namespaceId, count: deleted.length });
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
      notice = $t("source.lockfileBuiltNotice", { count: lockfile.components.length, channel: lockfile.channel });
    });
  }

  function runDoctor() {
    void run(async () => {
      doctor = await packageDoctor(installRoot.trim());
      notice = doctor.healthy
        ? $t("source.doctorAllOk")
        : $t("source.doctorSomeBad");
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
      notice = $t("source.rolledBackNotice", { components: report.removedComponents.length, files: report.deletedFiles });
      rollbackPlan = null;
      doctor = await packageDoctor(installRoot.trim());
    });
  }
</script>

<fieldset>
  <legend>{$t("source.title")}</legend>
  <p class="muted">
    {$t("source.intro")}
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
      {$t("source.sourceId")}
      <input bind:value={sourceId} autocomplete="off" spellcheck="false" />
    </label>
    <label>
      {$t("source.sourceName")}
      <input bind:value={sourceName} autocomplete="off" />
    </label>
    <label>
      {$t("source.kind")}
      <select bind:value={sourceKind}>
        <option value="git">{$t("source.gitHttps")}</option>
        <option value="local-directory">{$t("source.localDirectoryOption")}</option>
      </select>
    </label>
    <label>
      {$t("source.channel")}
      <select bind:value={channel}>
        <option value="stable">{$t("source.stableChannel")}</option>
        <option value="rolling">{$t("source.rollingChannel")}</option>
      </select>
    </label>
  </div>
  <label>
    {sourceKind === "git" ? $t("source.gitUrlLabel") : $t("source.localDirectory")}
    <input bind:value={sourceLocation} autocomplete="off" spellcheck="false" />
  </label>
  {#if sourceKind === "git"}
    <label>
      {$t("source.cacheRoot")}
      <input bind:value={cacheRoot} autocomplete="off" spellcheck="false" />
    </label>
    <label class="approve">
      <input type="checkbox" bind:checked={approveNetwork} />
      <span>
        {$t("source.approveNetwork")}
      </span>
    </label>
  {/if}
  <div class="preview-buttons">
    <button type="button" disabled={busy || !inDesktopShell} onclick={loadDefaultSource}>
      {$t("source.loadBuiltIn")}
    </button>
    <button
      type="button"
      disabled={busy || !inDesktopShell || (sourceKind === "git" && !approveNetwork)}
      onclick={refreshSource}
    >
      {sourceKind === "git" ? $t("source.refreshNetwork") : $t("source.readLocal")}
    </button>
    <button type="button" disabled={busy || !inDesktopShell} onclick={readCatalog}>
      {$t("source.readCatalogOffline")}
    </button>
  </div>
  <p class="muted">
    {$t("source.catalogRootLine", { path: localRoot })}
  </p>

  {#if catalog}
    {#each catalog.warnings as warning (warning)}
      <p class="status-warning" role="note">{warning}</p>
    {/each}
    <div class="catalog-filters">
      <label>
        {$t("source.searchPlugins")}
        <input bind:value={search} placeholder={$t("source.searchPlaceholder")} autocomplete="off" />
      </label>
      <label>
        {$t("source.trustLevel")}
        <select bind:value={trustLevel}>
          <option value="try-then-promote">{$t("source.tryThenPromote")}</option>
          <option value="native">{$t("source.nativeTrust")}</option>
          <option value="sandboxed">{$t("source.sandboxedTrust")}</option>
        </select>
      </label>
    </div>

    <div class="source-grid" aria-label={$t("source.sourcePlugins")}>
      {#each visiblePlugins as plugin (plugin.namespaceId)}
        <article class="source-card">
          <h3>
            {plugin.name}
            <span class="format-status">{plugin.version ?? $t("source.versionUnknown")}</span>
          </h3>
          <p class="muted catalog-meta">
            <code>{plugin.id}</code> → <code>{plugin.namespaceId}</code>
            {#if plugin.pluginApi !== null}· plugin_api {plugin.pluginApi}{/if}
          </p>
          {#if plugin.description}
            <p class="muted">{plugin.description}</p>
          {/if}
          <dl>
            <dt>{$t("catalog.author")}</dt>
            <dd>{plugin.author ?? $t("common.unknown")}</dd>
            <dt>{$t("source.licensePerPlugin")}</dt>
            <dd>
              {plugin.license ??
                $t("source.licenseNotDeclared")}
            </dd>
            <dt>{$t("source.dependencies")}</dt>
            <dd>
              {plugin.dependencies.length
                ? plugin.dependencies.join(", ")
                : $t("adapter.noneDeclared")}
            </dd>
            {#if plugin.tags.length}
              <dt>{$t("source.tags")}</dt>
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
              <span>{$t("source.pinInLockfile")}</span>
            </label>
            <button
              type="button"
              disabled={busy || !inDesktopShell}
              onclick={() => planComponent(plugin)}
            >
              {$t("common.planInstall")}
            </button>
          </div>
        </article>
      {/each}
    </div>
    {#if visiblePlugins.length === 0}
      <p class="muted">{$t("source.noPluginsMatch")}</p>
    {/if}

    <div class="preview-buttons">
      <button
        type="button"
        disabled={busy || !inDesktopShell || selectedIds.length === 0 || !catalog.commit}
        onclick={buildLockfile}
      >
        {$t("source.buildLockfile", { count: selectedIds.length })}
      </button>
    </div>
    {#if !catalog.commit}
      <p class="status-warning" role="note">
        {$t("source.noCommit")}
      </p>
    {/if}
    {#if lockfile}
      <div class="import-card" aria-label={$t("package.lockfile")}>
        <h4>
          {$t("source.lockfileTitle", {
            channel: lockfile.channel,
            count: lockfile.components.length,
          })}
        </h4>
        <ul>
          {#each lockfile.components as component (component.namespaceId)}
            <li>
              <code>{component.namespaceId}</code>
              {component.version ?? ""} @
              <code>{component.commit.slice(0, 12)}…</code>
              ({component.license ?? $t("source.licenseUnknown")})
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
          {$t("source.lockfileEmbedded")}
        </p>
      </div>
    {/if}
  {/if}

  {#if componentPlan}
    <div class="import-card" aria-label={$t("source.componentPlanLabel")}>
      <h4>
        {$t("source.installPlanTitle", {
          name: componentPlan.plugin.name,
          trust: componentPlan.trustLevel,
          state: componentPlan.state,
        })}
      </h4>
      <p>
        <code>{componentPlan.plugin.id}</code> →
        <code>{componentPlan.installDir}</code>
        {#if componentPlan.commit}
          {$t("source.atCommit", { commit: componentPlan.commit.slice(0, 12) })}
        {/if}
      </p>
      <p class="muted">
        {$t("source.planMeta", {
          license: componentPlan.plugin.license ?? $t("source.notDeclaredUnknown"),
          dependencies: componentPlan.plugin.dependencies.length
            ? componentPlan.plugin.dependencies.join(", ")
            : $t("adapter.noneDeclared"),
          sandbox: componentPlan.trust.sandboxAvailable
            ? $t("source.sandboxYes")
            : $t("source.sandboxNo"),
        })}
      </p>
      {#each componentPlan.warnings ?? [] as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
      <ul aria-label={$t("source.plannedComponentFiles")}>
        {#each componentPlan.files as file (file.path)}
          <li><code>{file.path}</code>: {file.action} {$t("common.sizeBytes", { size: file.size })}</li>
        {/each}
      </ul>
      {#if componentPlan.needsOverwriteApproval}
        <label class="approve">
          <input type="checkbox" bind:checked={approveComponentOverwrite} />
          <span>{$t("package.approveReplaceInstalled")}</span>
        </label>
      {/if}
      {#if componentPlan.trustLevel === "native" && componentPlan.trust.hasCode}
        <label class="approve">
          <input type="checkbox" bind:checked={acknowledgeUnsandboxed} />
          <span>
            {$t("source.understandTrusted")}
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
          ? $t("source.stageForInspection")
          : $t("source.applyInstallLibrary")}
      </button>
    </div>
  {/if}

  {#if staged}
    <div class="try-banner" aria-label={$t("source.stagedComponent")}>
      <span>
        {$t("source.stagedBanner", {
          id: staged.namespaceId,
          version: staged.version,
        })}
      </span>
      <label class="approve">
        <input type="checkbox" bind:checked={acknowledgeUnsandboxed} />
        <span>
          {$t("source.understandPromoting")}
        </span>
      </label>
      <button type="button" disabled={busy || !acknowledgeUnsandboxed} onclick={promoteStaged}>
        {$t("source.promote")}
      </button>
      <button type="button" disabled={busy} onclick={discardStaged}>
        {$t("source.discardStaged")}
      </button>
    </div>
  {/if}

  <h3>{$t("source.doctorRollback")}</h3>
  <p class="muted">
    {$t("source.doctorIntro", { path: installRoot })}
  </p>
  <div class="preview-buttons">
    <button type="button" disabled={busy || !inDesktopShell} onclick={runDoctor}>
      {$t("source.runDoctor")}
    </button>
    <button type="button" disabled={busy || !inDesktopShell} onclick={planRollback}>
      {$t("source.planRollback")}
    </button>
  </div>
  {#if doctor}
    <div aria-label={$t("source.doctorReportLabel")}>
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
            {$t("source.filesOk", {
              ok: component.files.filter((f) => f.status === "ok").length,
              total: component.files.length,
            })}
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
          {$t("source.unmanaged", { files: doctor.unmanaged.join(", ") })}
        </p>
      {/if}
    </div>
  {/if}
  {#if rollbackPlan}
    <div class="import-card" aria-label={$t("source.rollbackPlanLabel")}>
      <h4>{$t("source.rollbackPlanTitle", { count: rollbackPlan.components.length })}</h4>
      {#each rollbackPlan.warnings ?? [] as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
      <ul>
        {#each rollbackPlan.components as component (component.installDir)}
          <li>
            <code>{component.id} {component.version}</code> —
            {$t("source.recordedFiles", { count: component.files.length })}
          </li>
        {/each}
      </ul>
      {#if rollbackPlan.needsModifiedApproval}
        <label class="approve">
          <input type="checkbox" bind:checked={approveRollbackModified} />
          <span>{$t("source.approveDeleteModified")}</span>
        </label>
      {/if}
      <button
        type="button"
        disabled={busy ||
          rollbackPlan.components.length === 0 ||
          (rollbackPlan.needsModifiedApproval && !approveRollbackModified)}
        onclick={applyRollback}
      >
        {$t("source.applyRollback")}
      </button>
    </div>
  {/if}
</fieldset>
