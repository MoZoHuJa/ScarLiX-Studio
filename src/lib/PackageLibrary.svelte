<script lang="ts">
  import { t } from "./i18n";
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
      notice = $t("package.exportedNotice", { path: report.archivePath, size: report.archiveSize, sha: report.archiveSha256.slice(0, 12) });
    });
  }

  function inspectPackage() {
    void run(async () => {
      inspect = await packageInspect(archivePath.trim());
      uninstallId = inspect.manifest.id;
      uninstallVersion = inspect.manifest.version;
      notice = $t("package.inspectedNotice");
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
        $t("package.installedNotice", { path: report.installDir, written: report.written.length, unchanged: report.unchanged.length }) +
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
        $t("package.uninstalledNotice", { id: plan.packageId, version: plan.version, deleted: report.deleted.length, missing: report.missing.length }) +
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
  <h2 id="packages-heading">{$t("package.title")}</h2>
  <p class="muted">
    {$t("package.intro")}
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
    <legend>{$t("package.exportProject")}</legend>
    {#if projectPath}
      <p class="muted">
        {$t("package.projectLine", { path: projectPath })}
      </p>
    {:else}
      <p class="muted">{$t("package.openProjectFirst")}</p>
    {/if}
    <label>
      {$t("package.destinationArchive")}
      <input bind:value={exportDest} autocomplete="off" spellcheck="false" />
    </label>
    <label class="approve">
      <input type="checkbox" bind:checked={approveExportOverwrite} />
      <span>{$t("package.replaceArchive")}</span>
    </label>
    {#if exportLockfile}
      <p class="muted">
        {$t("package.lockfileReady", {
          count: exportLockfile.components.length,
          channel: exportLockfile.channel,
        })}
      </p>
    {/if}
    <label class="approve">
      <input type="checkbox" bind:checked={signExport} />
      <span>{$t("package.signManifest")}</span>
    </label>
    {#if signExport}
      <div class="seed-inputs">
        <label>
          {$t("package.signerLabel")}
          <input bind:value={signer} placeholder={$t("package.signerPlaceholder")} autocomplete="off" />
        </label>
        <label>
          {$t("package.keyEnvLabel")}
          <input bind:value={signingKeyEnv} autocomplete="off" spellcheck="false" />
        </label>
      </div>
      <p class="muted">
        {$t("package.keyNote")}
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
      {busy ? $t("common.working") : $t("package.export")}
    </button>

    {#if exportSanitization}
      <div aria-label={$t("package.sanitizationReport")}>
        <h3>{$t("package.exportSanitization")}</h3>
        {#if exportSanitization.findings.length === 0}
          <p class="status-ok">
            {$t("package.nothingPersonal")}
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
          <summary>{$t("capture.neverTracked")}</summary>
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
    <legend>{$t("package.inspectAndInstall")}</legend>
    <label>
      {$t("package.archive")}
      <input
        bind:value={archivePath}
        placeholder="~/scarlix-package.tar.gz"
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <label>
      {$t("package.installRootLabel")}
      <input bind:value={installRoot} autocomplete="off" spellcheck="false" />
    </label>
    <div class="preview-buttons">
      <button
        type="button"
        disabled={busy || !inDesktopShell || !archivePath.trim()}
        onclick={inspectPackage}
      >
        {$t("package.inspect")}
      </button>
      <button
        type="button"
        disabled={busy || !inDesktopShell || !archivePath.trim() || !installRoot.trim()}
        onclick={planInstall}
      >
        {$t("common.planInstall")}
      </button>
    </div>

    {#if inspect}
      <div aria-label={$t("package.inspectionLabel")}>
        <h3>
          {inspect.manifest.name} {inspect.manifest.version}
          (<code>{inspect.manifest.id}</code>)
        </h3>
        <dl>
          <dt>{$t("package.publisherAuthor")}</dt>
          <dd>{inspect.manifest.publisher ?? inspect.manifest.author}</dd>
          <dt>{$t("common.license")}</dt>
          <dd>{inspect.manifest.license}</dd>
          <dt>{$t("package.compatibility")}</dt>
          <dd>
            {$t("package.compatibilityLine", {
              sudp: inspect.manifest.sudpCompatibility,
              sdk: inspect.manifest.sdkCompatibility,
            })}
          </dd>
          <dt>{$t("adapter.permissions")}</dt>
          <dd>
            {inspect.manifest.permissions?.length
              ? inspect.manifest.permissions.join(", ")
              : $t("adapter.noneDeclared")}
          </dd>
          <dt>{$t("package.signature")}</dt>
          <dd>
            {inspect.signatureStatus.status}
            {#if inspect.signatureStatus.signer}
              {$t("package.signatureBy", {
                algorithm: inspect.signatureStatus.algorithm ?? "",
                signer: inspect.signatureStatus.signer,
              })}
            {/if}
          </dd>
          {#if inspect.manifest.lockfile}
            <dt>{$t("package.lockfile")}</dt>
            <dd>
              {$t("package.lockfileLine", {
                channel: inspect.manifest.lockfile.channel,
                count: inspect.manifest.lockfile.components.length,
              })}
            </dd>
          {/if}
          <dt>{$t("common.files")}</dt>
          <dd>{$t("package.filesLine", { count: inspect.fileCount, size: inspect.totalSize })}</dd>
          <dt>{$t("package.archiveSha256")}</dt>
          <dd><code>{inspect.archiveSha256}</code></dd>
        </dl>
        {#each inspect.warnings as warning (warning)}
          <p class="status-warning" role="note">{warning}</p>
        {/each}
        <ul aria-label={$t("package.filesLabel")}>
          {#each inspect.manifest.files as file (file.path)}
            <li><code>{file.path}</code> {$t("common.sizeBytes", { size: file.size })}</li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if installPlan && installPlanKey === installKey}
      <div aria-label={$t("package.installPlan")}>
        <h3>{$t("package.installPlan")}</h3>
        <p>
          {$t("package.installPlanLine", {
            name: installPlan.manifest.name,
            version: installPlan.manifest.version,
            author: installPlan.manifest.publisher ?? installPlan.manifest.author,
            path: installPlan.installDir,
          })}
        </p>
        {#each installPlan.warnings ?? [] as warning (warning)}
          <p class="status-warning" role="note">{warning}</p>
        {/each}
        <ul aria-label={$t("package.plannedChanges")}>
          {#each installPlan.files as file (file.path)}
            <li><code>{file.path}</code>: {file.action}</li>
          {/each}
        </ul>
        {#if installPlan.needsOverwriteApproval}
          <label class="approve">
            <input type="checkbox" bind:checked={approveOverwrite} />
            <span>{$t("package.approveReplaceInstalled")}</span>
          </label>
        {/if}
        <button
          type="button"
          disabled={busy ||
            (installPlan.needsOverwriteApproval && !approveOverwrite)}
          onclick={applyInstall}
        >
          {busy ? $t("common.installing") : $t("common.applyInstall")}
        </button>
      </div>
    {:else if installPlan}
      <p class="status-warning" role="note">
        {$t("package.installPlanStale")}
      </p>
    {/if}
  </fieldset>

  <fieldset>
    <legend>{$t("package.uninstall")}</legend>
    <label>
      {$t("package.packageId")}
      <input
        bind:value={uninstallId}
        placeholder="org.example.my-theme"
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <label>
      {$t("common.version")}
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
      {$t("package.planUninstall")}
    </button>

    {#if uninstallPlan && uninstallPlanKey === uninstallKey}
      <div aria-label={$t("package.uninstallPlan")}>
        <h3>
          {$t("package.uninstallTitle", {
            id: uninstallPlan.packageId,
            version: uninstallPlan.version,
          })}
        </h3>
        <p class="muted">
          {$t("package.onlyRecordedDeleted", { path: uninstallPlan.installDir })}
        </p>
        {#each uninstallPlan.warnings ?? [] as warning (warning)}
          <p class="status-warning" role="note">{warning}</p>
        {/each}
        <ul aria-label={$t("package.plannedDeletions")}>
          {#each uninstallPlan.files as file (file.path)}
            <li><code>{file.path}</code>: {file.action}</li>
          {/each}
        </ul>
        {#if uninstallPlan.needsModifiedApproval}
          <label class="approve">
            <input type="checkbox" bind:checked={approveModified} />
            <span>
              {$t("package.approveDeleteModified")}
            </span>
          </label>
        {/if}
        <button
          type="button"
          disabled={busy ||
            (uninstallPlan.needsModifiedApproval && !approveModified)}
          onclick={applyUninstall}
        >
          {busy ? $t("package.uninstalling") : $t("package.applyUninstall")}
        </button>
      </div>
    {:else if uninstallPlan}
      <p class="status-warning" role="note">
        {$t("package.uninstallPlanStale")}
      </p>
    {/if}
  </fieldset>
</section>
