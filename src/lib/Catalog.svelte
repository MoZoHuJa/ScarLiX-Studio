<script lang="ts">
  import { t } from "./i18n";
  import { onMount, untrack } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import {
    catalogScan,
    packageInstallApply,
    packageInstallPlan,
  } from "./api";
  import type {
    CatalogEntry,
    CommandError,
    InstallPlan,
    ThemeTokens,
  } from "./types";
  import ApplyTransaction from "./ApplyTransaction.svelte";
  import ThemePreview from "./ThemePreview.svelte";

  interface Props {
    inDesktopShell: boolean;
    /** Current draft tokens, for split comparison on the cards. */
    currentTokens: ThemeTokens | null;
    /** Local sources to prefill (recent project paths). */
    defaultSources: string[];
    tryingName: string | null;
    onTry: (entry: CatalogEntry) => void;
    onRevert: () => void;
    onKeep: () => void;
  }
  let {
    inDesktopShell,
    currentTokens,
    defaultSources,
    tryingName,
    onTry,
    onRevert,
    onKeep,
  }: Props = $props();

  let sourcesText = $state("");
  let entries = $state<CatalogEntry[]>([]);
  let scanWarnings = $state<string[]>([]);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");

  let query = $state("");
  let hue = $state<string>("all");
  let darkness = $state<"all" | "dark" | "light">("all");

  let installRoot = $state("~/.local/share/scarlix-studio/packages");
  let installPlan = $state<InstallPlan | null>(null);
  let installFor = $state<string>("");
  let approveOverwrite = $state(false);
  let lastTransaction = $state<{
    installDir: string;
    transactionId: string | null;
    backupDir: string | null;
  } | null>(null);

  const hues = [
    "all",
    "red",
    "orange",
    "yellow",
    "green",
    "cyan",
    "blue",
    "violet",
    "pink",
    "neutral",
  ];

  const filtered = $derived(
    entries.filter((entry) => {
      const q = query.trim().toLowerCase();
      if (
        q &&
        !`${entry.name} ${entry.id} ${entry.author ?? ""} ${entry.description ?? ""}`
          .toLowerCase()
          .includes(q)
      ) {
        return false;
      }
      if (hue !== "all" && entry.hueFamily !== hue) return false;
      if (darkness === "dark" && entry.isDark !== true) return false;
      if (darkness === "light" && entry.isDark !== false) return false;
      return true;
    }),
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

  function scan() {
    void run(async () => {
      const sources = sourcesText
        .split("\n")
        .map((s) => s.trim())
        .filter(Boolean);
      const result = await catalogScan(sources);
      entries = result.entries;
      scanWarnings = result.warnings;
      notice = `${entries.length} local theme(s) in the catalog. Nothing was downloaded.`;
    });
  }

  onMount(() => {
    if (defaultSources.length > 0 && !sourcesText) {
      sourcesText = defaultSources.join("\n");
    }
    if (inDesktopShell) scan();
  });

  function planInstall(entry: CatalogEntry) {
    if (!entry.sourcePath) return;
    const archivePath = entry.sourcePath;
    void run(async () => {
      installPlan = await packageInstallPlan(archivePath, installRoot.trim());
      installFor = entry.id;
      approveOverwrite = false;
    });
  }

  function applyInstall() {
    if (!installPlan) return;
    const plan = installPlan;
    void run(async () => {
      const report = await packageInstallApply(plan, approveOverwrite);
      notice = $t("common.installedTo", { path: report.installDir, written: report.written.length, unchanged: report.unchanged.length });
      lastTransaction = {
        installDir: report.installDir,
        transactionId: report.transactionId,
        backupDir: report.backupDir,
      };
      installPlan = null;
    });
  }

  function trustLabel(entry: CatalogEntry): string {
    switch (entry.trust) {
      case "own":
        return "own / local project";
      case "local-unverified":
        return "local package — author unverified";
      case "unknown-author":
        return "unknown author";
    }
  }
</script>

<section aria-labelledby="catalog-heading">
  <h2 id="catalog-heading">{$t("catalog.title")}</h2>
  <p class="muted">
    {$t("catalog.intro")}
  </p>
  {#if error}<p class="status-error" role="alert">{error}</p>{/if}
  {#if notice}<p class="status-ok" aria-live="polite">{notice}</p>{/if}
  {#each scanWarnings as warning (warning)}
    <p class="status-warning">{warning}</p>
  {/each}

  {#if tryingName}
    <div class="try-banner" role="status">
      <span>
        {$t("catalog.tryingBanner", { name: tryingName })}
      </span>
      <button type="button" onclick={onRevert}>{$t("common.revert")}</button>
      <button type="button" onclick={onKeep}>{$t("catalog.keepAsDraft")}</button>
    </div>
  {/if}

  <label>
    {$t("catalog.localSources")}
    <textarea bind:value={sourcesText} rows="3" spellcheck="false"></textarea>
  </label>
  <button type="button" disabled={busy || !inDesktopShell} onclick={scan}>
    {busy ? $t("common.scanning") : $t("catalog.scanLocal")}
  </button>

  <div class="catalog-filters">
    <label>
      {$t("common.search")}
      <input bind:value={query} type="search" placeholder={$t("catalog.searchPlaceholder")} />
    </label>
    <label>
      {$t("catalog.dominantColor")}
      <select bind:value={hue}>
        {#each hues as h (h)}
          <option value={h}>{h === "all" ? $t("catalog.allColors") : h}</option>
        {/each}
      </select>
    </label>
    <div class="segmented" role="group" aria-label={$t("catalog.darkOrLight")}>
      {#each ["all", "dark", "light"] as mode (mode)}
        <button
          type="button"
          class={darkness === mode ? "active" : ""}
          aria-pressed={darkness === mode}
          onclick={() => (darkness = mode as typeof darkness)}
        >
          {$t(`catalog.mode.${mode}`)}
        </button>
      {/each}
    </div>
  </div>

  {#if filtered.length === 0}
    <p class="muted">
      {$t("catalog.noMatch")}
    </p>
  {/if}

  <div class="catalog-grid">
    {#each filtered as entry (entry.sourceKind + entry.id + (entry.sourcePath ?? ""))}
      <article class="catalog-card">
        {#if entry.tokens && currentTokens}
          <div class="split-preview catalog-split">
            <figure class="split-side">
              <figcaption>{$t("common.current")}</figcaption>
              <ThemePreview tokens={currentTokens} label={$t("common.current")} />
            </figure>
            <figure class="split-side">
              <figcaption>{entry.name}</figcaption>
              <ThemePreview tokens={entry.tokens} label={entry.name} />
            </figure>
          </div>
        {:else if entry.tokens}
          <ThemePreview tokens={entry.tokens} label={entry.name} />
        {:else}
          <div
            class="palette-strip"
            role="img"
            aria-label="{entry.name} palette preview unavailable"
          >
            {#each entry.palette as color (color)}
              <span style="background: {safeColor(color)}"></span>
            {/each}
          </div>
        {/if}

        <div class="catalog-card-body">
          <h3>
            {entry.name}
            <span class="muted">v{entry.version}</span>
            {#if entry.dominantColor}
              <span
                class="dominant-dot"
                style="background: {safeColor(entry.dominantColor)}"
                title={$t("catalog.dominantColorLabel", { color: entry.dominantColor })}
                aria-label={$t("catalog.dominantColorLabel", { color: entry.dominantColor })}
              ></span>
            {/if}
          </h3>
          {#if entry.description}<p class="muted">{entry.description}</p>{/if}
          <dl class="catalog-meta">
            <dt>{$t("catalog.author")}</dt>
            <dd>{entry.author ?? $t("common.unknown")}</dd>
            <dt>{$t("common.license")}</dt>
            <dd>{entry.license ?? $t("catalog.notDeclared")}</dd>
            <dt>{$t("catalog.variant")}</dt>
            <dd>
              {entry.isDark === null
                ? $t("common.unknown")
                : entry.isDark
                  ? "dark"
                  : "light"}
              {#if entry.hueFamily}· {entry.hueFamily}{/if}
            </dd>
            <dt>{$t("catalog.dependsOn")}</dt>
            <dd>
              {entry.dependencies.length > 0
                ? entry.dependencies.join(", ")
                : "—"}
            </dd>
            {#if entry.permissions.length > 0}
              <dt>{$t("adapter.permissions")}</dt>
              <dd>{entry.permissions.join(", ")}</dd>
            {/if}
            <dt>{$t("adapter.trust")}</dt>
            <dd>{trustLabel(entry)}</dd>
          </dl>
          {#each entry.warnings as warning (warning)}
            <p class="status-warning catalog-warning">{warning}</p>
          {/each}

          <div class="catalog-actions">
            <button
              type="button"
              class="btn-apply"
              disabled={!entry.tokens || tryingName === entry.name}
              onclick={() => onTry(entry)}
            >
              {tryingName === entry.name ? $t("catalog.trying") : $t("catalog.tryLive")}
            </button>
            {#if entry.sourceKind === "local-package" && entry.sourcePath}
              <button
                type="button"
                disabled={busy || !inDesktopShell}
                onclick={() => planInstall(entry)}
              >
                {$t("common.planInstall")}
              </button>
            {/if}
          </div>

          {#if installPlan && installFor === entry.id}
            <div class="install-plan">
              <p>
                {$t("catalog.installTo", {
                  path: installPlan.installDir,
                  count: installPlan.files.length,
                })}
                {#if installPlan.needsOverwriteApproval}
                  {$t("catalog.replaceNeedsApproval")}
                {/if}
              </p>
              <label>
                {$t("catalog.installRoot")}
                <input bind:value={installRoot} autocomplete="off" />
              </label>
              {#if installPlan.needsOverwriteApproval}
                <label class="approve">
                  <input type="checkbox" bind:checked={approveOverwrite} />
                  {$t("catalog.approveReplace")}
                </label>
              {/if}
              <button
                type="button"
                disabled={busy ||
                  (installPlan.needsOverwriteApproval && !approveOverwrite)}
                onclick={applyInstall}
              >
                {$t("common.installPackage")}
              </button>
            </div>
          {/if}
        </div>
      </article>
    {/each}
  </div>

  {#if lastTransaction}
    <ApplyTransaction
      destDir={lastTransaction.installDir}
      transactionId={lastTransaction.transactionId}
      backupDir={lastTransaction.backupDir}
      {inDesktopShell}
    />
  {/if}
</section>
