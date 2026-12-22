<script lang="ts">
  import {
    packageExport,
    packageInspect,
    packageInstallApply,
    packageInstallPlan,
    packageUninstallApply,
    packageUninstallPlan,
  } from "./api";
  import type {
    CommandError,
    InstallPlan,
    PackageInspect,
    UninstallPlan,
  } from "./types";

  interface Props {
    /** Path of the open project, for package export. */
    projectPath: string | null;
    inDesktopShell: boolean;
  }
  let { projectPath, inDesktopShell }: Props = $props();

  let exportDest = $state("~/scarlix-package.tar.gz");
  let approveExportOverwrite = $state(false);
  let archivePath = $state("");
  let installRoot = $state("~/.local/share/scarlix-studio/packages");
  let inspect = $state<PackageInspect | null>(null);
  let installPlan = $state<InstallPlan | null>(null);
  let installPlanKey = $state("");
  let approveOverwrite = $state(false);
  let uninstallId = $state("");
  let uninstallVersion = $state("");
  let uninstallPlan = $state<UninstallPlan | null>(null);
  let uninstallPlanKey = $state("");
  let approveModified = $state(false);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");

  const installKey = $derived(JSON.stringify({ archivePath, installRoot }));
  const uninstallKey = $derived(
    JSON.stringify({ installRoot, uninstallId, uninstallVersion }),
  );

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

  function exportPackage() {
    if (!projectPath) return;
    const path = projectPath;
    void run(async () => {
      const report = await packageExport(
        path,
        exportDest.trim(),
        [],
        approveExportOverwrite,
      );
      archivePath = exportDest.trim();
      uninstallId = report.manifest.id;
      uninstallVersion = report.manifest.version;
      notice = `Package exported to ${report.archivePath} (${report.archiveSize} bytes, sha256 ${report.archiveSha256.slice(0, 12)}…).`;
    });
  }

  function inspectPackage() {
    void run(async () => {
      inspect = await packageInspect(archivePath.trim());
      uninstallId = inspect.manifest.id;
      uninstallVersion = inspect.manifest.version;
      notice = "Package inspected. Nothing was extracted or executed.";
    });
  }

  function planInstall() {
    void run(async () => {
      installPlan = await packageInstallPlan(
        archivePath.trim(),
        installRoot.trim(),
      );
      installPlanKey = installKey;
      approveOverwrite = false;
    });
  }

  function applyInstall() {
    if (!installPlan || installPlanKey !== installKey) return;
    const plan = installPlan;
    void run(async () => {
      const report = await packageInstallApply(plan, approveOverwrite);
      notice = `Installed to ${report.installDir} (${report.written.length} written, ${report.unchanged.length} unchanged).`;
      installPlan = null;
    });
  }

  function planUninstall() {
    void run(async () => {
      uninstallPlan = await packageUninstallPlan(
        installRoot.trim(),
        uninstallId.trim(),
        uninstallVersion.trim(),
      );
      uninstallPlanKey = uninstallKey;
      approveModified = false;
    });
  }

  function applyUninstall() {
    if (!uninstallPlan || uninstallPlanKey !== uninstallKey) return;
    const plan = uninstallPlan;
    void run(async () => {
      const report = await packageUninstallApply(plan, approveModified);
      notice = `Uninstalled ${plan.packageId} ${plan.version} (${report.deleted.length} deleted, ${report.missing.length} already missing).`;
      if (report.warnings.length > 0) {
        notice += ` ${report.warnings.join(" ")}`;
      }
      uninstallPlan = null;
    });
  }
</script>

<section aria-labelledby="packages-heading">
  <h2 id="packages-heading">Package Library</h2>
  <p class="muted">
    Deterministic .tar.gz packages with checksum-verified manifests.
    Inspecting a package extracts and executes nothing; install and
    uninstall are plan/apply into your own directory, and uninstall
    deletes only files Studio recorded at install time. Signature
    metadata is reported, not verified, by this version.
  </p>

  {#if error}
    <p class="status-error" role="alert">{error}</p>
  {/if}
  {#if notice}
    <p class="status-ok" aria-live="polite">{notice}</p>
  {/if}

  <fieldset>
    <legend>Export open project as package</legend>
    {#if projectPath}
      <p class="muted">
        Project: <code>{projectPath}</code>. The project manifest must
        declare a license. Save the project first — export packages
        what is on disk.
      </p>
    {:else}
      <p class="muted">Open a project first to export it as a package.</p>
    {/if}
    <label>
      Destination archive
      <input bind:value={exportDest} autocomplete="off" spellcheck="false" />
    </label>
    <label class="approve">
      <input type="checkbox" bind:checked={approveExportOverwrite} />
      <span>Replace the destination archive if it already exists</span>
    </label>
    <button
      type="button"
      disabled={busy || !inDesktopShell || !projectPath || !exportDest.trim()}
      onclick={exportPackage}
    >
      {busy ? "Working…" : "Export package"}
    </button>
  </fieldset>

  <fieldset>
    <legend>Inspect and install</legend>
    <label>
      Package archive
      <input
        bind:value={archivePath}
        placeholder="~/scarlix-package.tar.gz"
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <label>
      Install root (your directory, no root needed)
      <input bind:value={installRoot} autocomplete="off" spellcheck="false" />
    </label>
    <div class="preview-buttons">
      <button
        type="button"
        disabled={busy || !inDesktopShell || !archivePath.trim()}
        onclick={inspectPackage}
      >
        Inspect package
      </button>
      <button
        type="button"
        disabled={busy || !inDesktopShell || !archivePath.trim() || !installRoot.trim()}
        onclick={planInstall}
      >
        Plan install
      </button>
    </div>

    {#if inspect}
      <div aria-label="Package inspection">
        <h3>
          {inspect.manifest.name} {inspect.manifest.version}
          (<code>{inspect.manifest.id}</code>)
        </h3>
        <dl>
          <dt>Publisher / author</dt>
          <dd>{inspect.manifest.publisher ?? inspect.manifest.author}</dd>
          <dt>License</dt>
          <dd>{inspect.manifest.license}</dd>
          <dt>Compatibility</dt>
          <dd>
            SUDP {inspect.manifest.sudpCompatibility}, SDK
            {inspect.manifest.sdkCompatibility}
          </dd>
          <dt>Permissions</dt>
          <dd>
            {inspect.manifest.permissions?.length
              ? inspect.manifest.permissions.join(", ")
              : "none declared"}
          </dd>
          <dt>Files</dt>
          <dd>{inspect.fileCount} files, {inspect.totalSize} bytes</dd>
          <dt>Archive sha256</dt>
          <dd><code>{inspect.archiveSha256}</code></dd>
        </dl>
        {#each inspect.warnings as warning (warning)}
          <p class="status-warning" role="note">{warning}</p>
        {/each}
        <ul aria-label="Package files">
          {#each inspect.manifest.files as file (file.path)}
            <li><code>{file.path}</code> ({file.size} bytes)</li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if installPlan && installPlanKey === installKey}
      <div aria-label="Install plan">
        <h3>Install plan</h3>
        <p>
          {installPlan.manifest.name} {installPlan.manifest.version} by
          {installPlan.manifest.publisher ?? installPlan.manifest.author}
          → <code>{installPlan.installDir}</code>
        </p>
        {#each installPlan.warnings ?? [] as warning (warning)}
          <p class="status-warning" role="note">{warning}</p>
        {/each}
        <ul aria-label="Planned file changes">
          {#each installPlan.files as file (file.path)}
            <li><code>{file.path}</code>: {file.action}</li>
          {/each}
        </ul>
        {#if installPlan.needsOverwriteApproval}
          <label class="approve">
            <input type="checkbox" bind:checked={approveOverwrite} />
            <span>I approve replacing the existing installed files above</span>
          </label>
        {/if}
        <button
          type="button"
          disabled={busy ||
            (installPlan.needsOverwriteApproval && !approveOverwrite)}
          onclick={applyInstall}
        >
          {busy ? "Installing…" : "Apply install"}
        </button>
      </div>
    {:else if installPlan}
      <p class="status-warning" role="note">
        Archive or install root changed since planning. Plan again.
      </p>
    {/if}
  </fieldset>

  <fieldset>
    <legend>Uninstall</legend>
    <label>
      Package id
      <input
        bind:value={uninstallId}
        placeholder="org.example.my-theme"
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <label>
      Version
      <input
        bind:value={uninstallVersion}
        placeholder="1.0.0"
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <button
      type="button"
      disabled={busy ||
        !inDesktopShell ||
        !uninstallId.trim() ||
        !uninstallVersion.trim() ||
        !installRoot.trim()}
      onclick={planUninstall}
    >
      Plan uninstall
    </button>

    {#if uninstallPlan && uninstallPlanKey === uninstallKey}
      <div aria-label="Uninstall plan">
        <h3>
          Uninstall {uninstallPlan.packageId} {uninstallPlan.version}
        </h3>
        <p class="muted">
          Only files recorded at install time in
          <code>{uninstallPlan.installDir}</code> are deleted.
        </p>
        {#each uninstallPlan.warnings ?? [] as warning (warning)}
          <p class="status-warning" role="note">{warning}</p>
        {/each}
        <ul aria-label="Planned deletions">
          {#each uninstallPlan.files as file (file.path)}
            <li><code>{file.path}</code>: {file.action}</li>
          {/each}
        </ul>
        {#if uninstallPlan.needsModifiedApproval}
          <label class="approve">
            <input type="checkbox" bind:checked={approveModified} />
            <span>
              I approve deleting files that were modified since install
            </span>
          </label>
        {/if}
        <button
          type="button"
          disabled={busy ||
            (uninstallPlan.needsModifiedApproval && !approveModified)}
          onclick={applyUninstall}
        >
          {busy ? "Uninstalling…" : "Apply uninstall"}
        </button>
      </div>
    {:else if uninstallPlan}
      <p class="status-warning" role="note">
        Uninstall inputs changed since planning. Plan again.
      </p>
    {/if}
  </fieldset>
</section>
