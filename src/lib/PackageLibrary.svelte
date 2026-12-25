<script lang="ts">
  import { untrack } from "svelte";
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
  import ApplyTransaction from "./ApplyTransaction.svelte";
  import SourceLibrary from "./SourceLibrary.svelte";
  import type { PackageLockfile } from "./types";

  interface Props {
    /** Path of the open project, for package export. */
    projectPath: string | null;
    inDesktopShell: boolean;
  }
  let { projectPath, inDesktopShell }: Props = $props();

  let exportDest = $state("~/scarlix-package.tar.gz");
  let approveExportOverwrite = $state(false);
  // Milestone K: optional lockfile (built in SourceLibrary) and
  // HMAC signing. Only the environment variable *name* is held
  // here; the key itself never enters the frontend or the project.
  let exportLockfile = $state<PackageLockfile | null>(null);
  let signExport = $state(false);
  let signer = $state("");
  let signingKeyEnv = $state("SCARLIX_PACKAGE_SIGNING_KEY");
  let exportSanitization = $state<import("./types").SanitizationReport | null>(
    null,
  );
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
  // Last install/uninstall transaction, for undo/doctor (Milestone G).
  let lastTransaction = $state<{
    installDir: string;
    transactionId: string | null;
    backupDir: string | null;
  } | null>(null);

  const installKey = $derived(JSON.stringify({ archivePath, installRoot }));
  const uninstallKey = $derived(
    JSON.stringify({ installRoot, uninstallId, uninstallVersion }),
  );

  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void installRoot;
    untrack(() => {
      if (installPlan) {
        installPlan = null;
        approveOverwrite = false;
      }
    });
  });
  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void archivePath;
    untrack(() => {
      if (installPlan) {
        installPlan = null;
        approveOverwrite = false;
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

  function exportPackage() {
    if (!projectPath) return;
    const path = projectPath;
    void run(async () => {
      const report = await packageExport(
        path,
        exportDest.trim(),
        [],
        approveExportOverwrite,
        {
          lockfile: exportLockfile,
          signAs: signExport ? signer.trim() || null : null,
          signingKeyEnv: signExport ? signingKeyEnv.trim() : null,
        },
      );
      archivePath = exportDest.trim();
      uninstallId = report.manifest.id;
      uninstallVersion = report.manifest.version;
      exportSanitization = report.sanitization;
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
      notice =
        `Installed to ${report.installDir} (${report.written.length} written, ${report.unchanged.length} unchanged)` +
        (report.transactionId ? `; transaction ${report.transactionId}` : "") +
        `.`;
      lastTransaction = {
        installDir: report.installDir,
        transactionId: report.transactionId,
        backupDir: report.backupDir,
      };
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
      notice =
        `Uninstalled ${plan.packageId} ${plan.version} (${report.deleted.length} deleted, ${report.missing.length} already missing)` +
        (report.transactionId ? `; transaction ${report.transactionId}` : "") +
        `.`;
      if (report.warnings.length > 0) {
        notice += ` ${report.warnings.join(" ")}`;
      }
      lastTransaction = {
        installDir: report.installDir,
        transactionId: report.transactionId,
        backupDir: report.backupDir,
      };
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
    deletes only files Studio recorded at install time. Packages can
    carry a component lockfile pinning exact source commits and an
    HMAC-SHA256 signature (shared-key proof, not a public publisher
    identity — no Ed25519 dependency is bundled).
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
    {#if exportLockfile}
      <p class="muted">
        Lockfile ready: {exportLockfile.components.length} component(s)
        pinned on the {exportLockfile.channel} channel — it will be
        embedded in this export.
      </p>
    {/if}
    <label class="approve">
      <input type="checkbox" bind:checked={signExport} />
      <span>Sign the package manifest (HMAC-SHA256, shared key)</span>
    </label>
    {#if signExport}
      <div class="seed-inputs">
        <label>
          Signer label
          <input bind:value={signer} placeholder="your name or handle" autocomplete="off" />
        </label>
        <label>
          Key environment variable (name only — never the key)
          <input bind:value={signingKeyEnv} autocomplete="off" spellcheck="false" />
        </label>
      </div>
      <p class="muted">
        The key is read from that environment variable at export time
        and never stored in the project, the package or any log. An
        HMAC proves a holder of the shared key produced the package;
        it is not a public publisher identity.
      </p>
    {/if}
    <button
      type="button"
      disabled={busy ||
        !inDesktopShell ||
        !projectPath ||
        !exportDest.trim() ||
        (signExport && !signer.trim())}
      onclick={exportPackage}
    >
      {busy ? "Working…" : "Export package"}
    </button>

    {#if exportSanitization}
      <div aria-label="Export sanitization report">
        <h3>Export sanitization</h3>
        {#if exportSanitization.findings.length === 0}
          <p class="status-ok">
            Nothing personal was found — the export was already clean.
          </p>
        {:else}
          <ul>
            {#each exportSanitization.findings as finding (finding.path + finding.kind)}
              <li>
                <code>{finding.path}</code> — {finding.kind}
                {finding.action}
              </li>
            {/each}
          </ul>
        {/if}
        <details>
          <summary>What is never tracked or exported</summary>
          <ul class="checklist">
            {#each exportSanitization.checklist as item (item.id)}
              <li class="check-pass">
                <strong>{item.label}</strong>
                {item.detail}
              </li>
            {/each}
          </ul>
        </details>
      </div>
    {/if}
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
          <dt>Signature</dt>
          <dd>
            {inspect.signatureStatus.status}
            {#if inspect.signatureStatus.signer}
              — {inspect.signatureStatus.algorithm} by
              {inspect.signatureStatus.signer}
            {/if}
          </dd>
          {#if inspect.manifest.lockfile}
            <dt>Lockfile</dt>
            <dd>
              {inspect.manifest.lockfile.channel} channel,
              {inspect.manifest.lockfile.components.length} component(s)
              pinned to exact commits
            </dd>
          {/if}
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
