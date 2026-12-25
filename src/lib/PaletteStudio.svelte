<script lang="ts">
  import { t } from "./i18n";
  import { untrack } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import {
    themeApplyFormatExport,
    themeExportFormats,
    themeGenerateFromImage,
    themeGenerateFromSeeds,
    themeGenerateOffline,
    themeImportBase16,
    themeImportColors,
    themeImportPresets,
    themePaletteCatalog,
    themePlanFormatExport,
    themeSpecializeVariant,
    themeVariantPair,
  } from "./api";
  import type {
    CommandError,
    ExportApplyReport,
    ExportFormatInfo,
    ExportPlan,
    GeneratedPalette,
    ImportedTheme,
    PaletteCatalog,
    ProjectManifest,
    ThemeTokens,
    ThemeVariant,
    VariantPair,
  } from "./types";
  import ApplyTransaction from "./ApplyTransaction.svelte";
  import ThemePreview from "./ThemePreview.svelte";

  interface Props {
    tokens: ThemeTokens;
    manifest: ProjectManifest;
    inDesktopShell: boolean;
  }
  let { tokens = $bindable(), manifest, inDesktopShell }: Props = $props();

  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void formatDest;
    untrack(() => {
      if (formatPlan) {
        formatPlan = null;
      }
    });
  });

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") {
      const list = (err.issues ?? [])
        .map((i) => `${i.path}: ${i.message}`)
        .join("; ");
      return list ? `${err.message} — ${list}` : err.message;
    }
    return String(e);
  }

  /** Display-only variant guess from the background; the backend
   * is the authority when specialising. */
  function guessVariant(t: ThemeTokens): ThemeVariant {
    const hex = t.colors.background ?? "#10131c";
    const match = /^#([0-9a-f]{6})$/i.exec(hex);
    if (!match) return "dark";
    const n = parseInt(match[1], 16);
    const luminance =
      (0.2126 * ((n >> 16) & 255) + 0.7152 * ((n >> 8) & 255) + 0.0722 * (n & 255)) /
      255;
    return luminance > 0.55 ? "light" : "dark";
  }
  const currentVariant = $derived(guessVariant(tokens));

  // --- Catalog (modes + offline palettes) ---
  let catalog = $state<PaletteCatalog | null>(null);
  let catalogError = $state("");
  $effect(() => {
    if (!inDesktopShell || catalog) return;
    themePaletteCatalog()
      .then((value) => (catalog = value))
      .catch((e) => (catalogError = errorMessage(e)));
  });

  // --- Dark/light specialisation (J3) ---
  let pair = $state<VariantPair | null>(null);
  let variantBusy = $state(false);
  let variantError = $state("");
  let pairTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const snapshot = JSON.stringify(tokens);
    if (!inDesktopShell) return;
    clearTimeout(pairTimer);
    pairTimer = setTimeout(() => {
      themeVariantPair(JSON.parse(snapshot) as ThemeTokens)
        .then((value) => {
          if (JSON.stringify(tokens) === snapshot) pair = value;
        })
        .catch(() => (pair = null));
    }, 250);
    return () => clearTimeout(pairTimer);
  });

  async function switchVariant(variant: ThemeVariant) {
    if (variant === currentVariant || variantBusy) return;
    variantBusy = true;
    variantError = "";
    try {
      // Atomic whole-set specialisation in the backend; Studio
      // itself restyles from the new draft tokens immediately.
      tokens = await themeSpecializeVariant(tokens, variant);
      generated = null;
    } catch (e) {
      variantError = errorMessage(e);
    } finally {
      variantBusy = false;
    }
  }

  // --- Palette generation (J1) ---
  let mode = $state("midnight");
  let source = $state<"wallpaper" | "offline" | "seeds">("wallpaper");
  let wallpaperPath = $state("");
  let seedInputs = $state(["#7C6CFF", "#39C2C9", "#F2B263", "#1B2138"]);
  let generated = $state<GeneratedPalette | null>(null);
  let generateBusy = $state(false);
  let generateError = $state("");

  async function runGenerate(action: () => Promise<GeneratedPalette>) {
    generateBusy = true;
    generateError = "";
    try {
      generated = await action();
    } catch (e) {
      generated = null;
      generateError = errorMessage(e);
    } finally {
      generateBusy = false;
    }
  }

  function useGenerated() {
    if (!generated) return;
    tokens = JSON.parse(JSON.stringify(generated.tokens)) as ThemeTokens;
    generated = null;
  }

  // --- Export formats (J2) ---
  let formats = $state<ExportFormatInfo[]>([]);
  $effect(() => {
    if (!inDesktopShell || formats.length > 0) return;
    themeExportFormats()
      .then((value) => (formats = value))
      .catch(() => (formats = []));
  });
  let exportFormat = $state("colors-json");
  let formatDest = $state("");
  let formatPlan = $state<ExportPlan | null>(null);
  let formatPlanSnapshot = $state("");
  let formatApprove = $state(false);
  let formatBusy = $state(false);
  let formatError = $state("");
  let formatNotice = $state("");
  let lastFormatApply = $state<ExportApplyReport | null>(null);
  const formatNeedsApproval = $derived(
    formatPlan !== null && formatPlan.files.some((f) => f.action === "replace"),
  );
  const formatPlanStale = $derived(
    formatPlan !== null &&
      formatPlanSnapshot !==
        JSON.stringify({ manifest, tokens, formatDest, exportFormat }),
  );

  async function planFormat() {
    formatBusy = true;
    formatError = "";
    formatNotice = "";
    formatApprove = false;
    try {
      formatPlan = await themePlanFormatExport(
        manifest,
        tokens,
        formatDest.trim(),
        exportFormat,
      );
      formatPlanSnapshot = JSON.stringify({
        manifest,
        tokens,
        formatDest,
        exportFormat,
      });
    } catch (e) {
      formatPlan = null;
      formatError = errorMessage(e);
    } finally {
      formatBusy = false;
    }
  }

  async function applyFormat() {
    if (!formatPlan || formatPlanStale) return;
    formatBusy = true;
    formatError = "";
    try {
      const report = await themeApplyFormatExport(formatPlan, formatApprove);
      formatNotice =
        $t("common.exportedToPrefix", { path: report.destDir }) +
        (report.written.length
          ? $t("common.wroteFiles", { files: report.written.join(", ") })
          : $t("common.nothingToWrite")) +
        (report.transactionId ? $t("common.transactionSuffix", { id: report.transactionId }) : "") +
        ".";
      lastFormatApply = report;
      formatPlan = null;
      formatApprove = false;
    } catch (e) {
      formatError = errorMessage(e);
    } finally {
      formatBusy = false;
    }
  }

  // --- Import (J2) ---
  let importKind = $state<"colors" | "presets" | "base16">("presets");
  let importText = $state("");
  let imported = $state<ImportedTheme[]>([]);
  let importBusy = $state(false);
  let importError = $state("");

  async function runImport() {
    importBusy = true;
    importError = "";
    try {
      imported =
        importKind === "colors"
          ? [await themeImportColors(importText, tokens)]
          : importKind === "base16"
            ? [await themeImportBase16(importText, tokens)]
            : await themeImportPresets(importText, tokens);
    } catch (e) {
      imported = [];
      importError = errorMessage(e);
    } finally {
      importBusy = false;
    }
  }

  function useImported(theme: ImportedTheme) {
    tokens = JSON.parse(JSON.stringify(theme.tokens)) as ThemeTokens;
    generated = null;
  }
</script>

<section aria-labelledby="palette-studio-heading">
  <h2 id="palette-studio-heading">{$t("nav.paletteVariants")}</h2>
  <p>
    {$t("palette.intro")}
  </p>
  {#if catalogError}
    <p class="status-error" role="alert">Palette catalog unavailable: {catalogError}</p>
  {/if}

  <h3>{$t("palette.darkLight")}</h3>
  <p>
    {$t("palette.variantIntro")}
  </p>
  {#if variantError}
    <p class="status-error" role="alert">{variantError}</p>
  {/if}
  <div class="segmented segmented-large" role="group" aria-label={$t("palette.themeVariant")}>
    <button
      type="button"
      class={{ active: currentVariant === "dark" }}
      aria-pressed={currentVariant === "dark"}
      disabled={!inDesktopShell || variantBusy}
      onclick={() => void switchVariant("dark")}
    >
      {$t("palette.dark")}
    </button>
    <button
      type="button"
      class={{ active: currentVariant === "light" }}
      aria-pressed={currentVariant === "light"}
      disabled={!inDesktopShell || variantBusy}
      onclick={() => void switchVariant("light")}
    >
      {$t("palette.light")}
    </button>
  </div>
  {#if pair}
    <div class="split-preview palette-split">
      <figure class="split-side">
        <figcaption>
          Dark{pair.sourceVariant === "dark" ? $t("palette.yoursSuffix") : $t("palette.derivedSuffix")}
        </figcaption>
        <ThemePreview tokens={pair.dark} label={$t("palette.darkVariant")} />
      </figure>
      <figure class="split-side">
        <figcaption>
          Light{pair.sourceVariant === "light" ? $t("palette.yoursSuffix") : $t("palette.derivedSuffix")}
        </figcaption>
        <ThemePreview tokens={pair.light} label={$t("palette.lightVariant")} />
      </figure>
    </div>
  {/if}

  <h3>{$t("palette.generateFrom")}</h3>
  {#if catalog}
    <div class="mode-grid" role="radiogroup" aria-label={$t("palette.generationMode")}>
      {#each catalog.modes as item (item.id)}
        <button
          type="button"
          class={["mode-card", { active: mode === item.id }]}
          role="radio"
          aria-checked={mode === item.id}
          onclick={() => (mode = item.id)}
        >
          <strong>{item.label}</strong>
          <span class="mode-variant">{item.variant}</span>
          <span class="muted">{item.description}</span>
        </button>
      {/each}
    </div>
  {/if}

  <div class="segmented" role="group" aria-label={$t("palette.source")}>
    <button
      type="button"
      class={{ active: source === "wallpaper" }}
      aria-pressed={source === "wallpaper"}
      onclick={() => (source = "wallpaper")}
    >
      {$t("palette.wallpaper")}
    </button>
    <button
      type="button"
      class={{ active: source === "offline" }}
      aria-pressed={source === "offline"}
      onclick={() => (source = "offline")}
    >
      {$t("palette.offlinePalettes")}
    </button>
    <button
      type="button"
      class={{ active: source === "seeds" }}
      aria-pressed={source === "seeds"}
      onclick={() => (source = "seeds")}
    >
      {$t("palette.dominantColors")}
    </button>
  </div>

  {#if generateError}
    <p class="status-error" role="alert">{generateError}</p>
  {/if}

  {#if source === "wallpaper"}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        void runGenerate(() =>
          themeGenerateFromImage(tokens, wallpaperPath.trim(), mode),
        );
      }}
    >
      <label>
        {$t("palette.wallpaperPath")}
        <input
          bind:value={wallpaperPath}
          required
          placeholder="~/Pictures/wallpaper.jpg"
          autocomplete="off"
        />
      </label>
      {#if catalog}
        <p class="muted">{catalog.imageLimits}</p>
      {/if}
      <button type="submit" disabled={generateBusy || !inDesktopShell}>
        {generateBusy ? $t("palette.sampling") : $t("palette.generate")}
      </button>
    </form>
  {:else if source === "offline"}
    {#if catalog}
      <div class="offline-grid">
        {#each catalog.offlinePalettes as palette (palette.id)}
          <button
            type="button"
            class="offline-card"
            disabled={generateBusy || !inDesktopShell}
            onclick={() =>
              void runGenerate(() =>
                themeGenerateOffline(tokens, palette.id, mode),
              )}
          >
            <span class="seed-strip" aria-hidden="true">
              {#each palette.seedColors as hex (hex)}
                <span style="background: {safeColor(hex)}"></span>
              {/each}
            </span>
            <strong>{palette.name}</strong>
            <span class="muted">{palette.description}</span>
          </button>
        {/each}
      </div>
      <p class="muted">
        {$t("palette.seedIntro")}
      </p>
    {/if}
  {:else}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        void runGenerate(() =>
          themeGenerateFromSeeds(
            tokens,
            seedInputs.map((s) => s.trim()).filter(Boolean),
            mode,
          ),
        );
      }}
    >
      <div class="seed-inputs">
        {#each seedInputs as _seed, index (index)}
          <label>
            Color {index + 1}
            <span class="color-inputs">
              <input
                type="color"
                value={/^#[0-9a-fA-F]{6}$/.test(seedInputs[index])
                  ? seedInputs[index]
                  : "#000000"}
                aria-label={$t("palette.seedPickerLabel", { index: index + 1 })}
                oninput={(e) => (seedInputs[index] = e.currentTarget.value)}
              />
              <input
                type="text"
                bind:value={seedInputs[index]}
                aria-label={$t("palette.seedHexLabel", { index: index + 1 })}
                autocomplete="off"
                spellcheck="false"
              />
            </span>
          </label>
        {/each}
      </div>
      <p class="muted">
        {$t("palette.dominantIntro")}
      </p>
      <button type="submit" disabled={generateBusy || !inDesktopShell}>
        {generateBusy ? $t("palette.generating") : $t("palette.generate")}
      </button>
    </form>
  {/if}

  {#if generated}
    <h4>
      {generated.modeLabel} palette
      <span class="muted">from {generated.source}</span>
    </h4>
    <div class="seed-strip seed-strip-large" aria-label={$t("palette.seedColors")}>
      {#each generated.seedColors as seed (seed.hex)}
        <span
          style="background: {safeColor(seed.hex)}; flex-grow: {safeNumber(seed.share, 0.04, 1, 0.04)}"
          title="{seed.hex} ({Math.round(seed.share * 100)}%)"
        ></span>
      {/each}
    </div>
    <p class="muted">
      Seeds:
      {#each generated.seedColors as seed, index (seed.hex)}
        {index > 0 ? ", " : ""}<code>{seed.hex}</code>
        ({Math.round(seed.share * 100)}%)
      {/each}
    </p>
    {#each generated.notes as note (note)}
      <p class="status-warning" role="note">{note}</p>
    {/each}
    <div class="split-preview palette-split">
      <figure class="split-side">
        <figcaption>{$t("palette.beforeDraft")}</figcaption>
        <ThemePreview {tokens} label={$t("common.before")} />
      </figure>
      <figure class="split-side">
        <figcaption>{$t("common.after")} — {generated.modeLabel}</figcaption>
        <ThemePreview tokens={generated.tokens} label={$t("common.after")} />
      </figure>
    </div>
    <ul class="contrast-list" aria-label={$t("palette.contrastChecks")}>
      {#each generated.contrast as check (check.pair)}
        <li>
          <code>{check.pair}</code> {check.ratio.toFixed(2)}:1
          <span class={check.passesAa ? "status-ok" : "muted"}>
            {check.passesAa ? "AA" : $t("palette.belowAa")}
          </span>
        </li>
      {/each}
    </ul>
    <div class="capture-actions">
      <button type="button" class="btn-apply" onclick={useGenerated}>
        {$t("palette.usePalette")}
      </button>
      <button type="button" onclick={() => (generated = null)}>{$t("common.discard")}</button>
    </div>
    <p class="muted">
      {$t("palette.useIntro")}
    </p>
  {/if}

  <h3>{$t("palette.exportFormats")}</h3>
  <p>
    {$t("palette.formatsIntro")}
  </p>
  {#if formats.length > 0}
    <ul class="format-list">
      {#each formats as format (format.id)}
        <li>
          <label class="format-option">
            <input
              type="radio"
              name="export-format"
              value={format.id}
              bind:group={exportFormat}
              disabled={format.status !== "supported"}
            />
            <span>
              <strong>{format.label}</strong>
              <span
                class={["format-status", { "status-warning": format.status === "unknown" }]}
              >
                {format.status}
              </span>
              <span class="muted">{format.description}</span>
            </span>
          </label>
        </li>
      {/each}
    </ul>
  {/if}
  {#if formatError}
    <p class="status-error" role="alert">{formatError}</p>
  {/if}
  {#if formatNotice}
    <p class="status-ok" aria-live="polite">{formatNotice}</p>
  {/if}
  {#if lastFormatApply}
    <ApplyTransaction
      destDir={lastFormatApply.destDir}
      transactionId={lastFormatApply.transactionId}
      backupDir={lastFormatApply.backupDir}
      {inDesktopShell}
    />
  {/if}
  <form
    onsubmit={(e) => {
      e.preventDefault();
      void planFormat();
    }}
  >
    <label>
      {$t("common.exportDirectory")}
      <input
        bind:value={formatDest}
        required
        placeholder="~/exports/my-theme"
        autocomplete="off"
      />
    </label>
    <button type="submit" disabled={formatBusy || !inDesktopShell}>
      {formatBusy ? $t("common.working") : $t("palette.planFormatExport")}
    </button>
  </form>
  {#if formatPlan}
    <h4>{$t("common.exportPlanFor", { path: formatPlan.destDir })}</h4>
    {#each formatPlan.warnings ?? [] as warning (warning)}
      <p class="status-warning" role="note">{warning}</p>
    {/each}
    <ul aria-label={$t("palette.plannedFormatFiles")}>
      {#each formatPlan.files as file (file.relativePath)}
        <li>
          <code>{file.relativePath}</code> — {file.action}
          <span class="muted">(sha256 {file.contentHash.slice(0, 12)}…)</span>
        </li>
      {/each}
    </ul>
    {#if formatPlanStale}
      <p class="status-warning" role="alert">
        {$t("palette.planStale")}
      </p>
    {/if}
    {#if formatNeedsApproval}
      <label class="approve">
        <input type="checkbox" bind:checked={formatApprove} />
        {$t("common.approveReplace")}
      </label>
    {/if}
    <button
      type="button"
      class="btn-apply"
      disabled={formatBusy ||
        formatPlanStale ||
        (formatNeedsApproval && !formatApprove)}
      onclick={() => void applyFormat()}
    >
      {formatBusy ? $t("common.applying") : $t("palette.applyFormatExport")}
    </button>
  {/if}

  <h3>{$t("palette.importTheme")}</h3>
  <p>{$t("palette.importIntro")}</p>
  <div class="segmented" role="group" aria-label={$t("palette.importFormat")}>
    <button
      type="button"
      class={{ active: importKind === "presets" }}
      aria-pressed={importKind === "presets"}
      onclick={() => (importKind = "presets")}
    >
      presets.json
    </button>
    <button
      type="button"
      class={{ active: importKind === "colors" }}
      aria-pressed={importKind === "colors"}
      onclick={() => (importKind = "colors")}
    >
      colors.json
    </button>
    <button
      type="button"
      class={{ active: importKind === "base16" }}
      aria-pressed={importKind === "base16"}
      onclick={() => (importKind = "base16")}
    >
      base16 YAML
    </button>
  </div>
  {#if importError}
    <p class="status-error" role="alert">{importError}</p>
  {/if}
  <form
    onsubmit={(e) => {
      e.preventDefault();
      void runImport();
    }}
  >
    <label>
      {importKind === "base16" ? $t("palette.schemeYaml") : $t("palette.documentJson")}
      <textarea
        bind:value={importText}
        required
        rows="7"
        spellcheck="false"
        placeholder={importKind === "base16"
          ? 'system: "base16"&#10;name: "My Scheme"&#10;palette:&#10;  base00: "#10131C"'
          : '[{"name":"Ocean","colors":{"primary":"#2E7FC2","background":"#0B1620"}}]'}
      ></textarea>
    </label>
    <button type="submit" disabled={importBusy || !inDesktopShell}>
      {importBusy ? $t("common.reading") : $t("palette.readImport")}
    </button>
  </form>
  {#each imported as theme, index (index)}
    <article class="import-card">
      <div class="seed-strip" aria-hidden="true">
        {#each ["background", "surface", "primary", "secondary", "accent", "text"] as name (name)}
          <span style="background: {safeColor(theme.tokens.colors[name])}"></span>
        {/each}
      </div>
      <h4>
        {theme.name ?? "Imported theme"}
        {#if theme.variant}<span class="muted">({theme.variant})</span>{/if}
      </h4>
      {#each theme.warnings as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
      <div class="split-preview palette-split">
        <figure class="split-side">
          <figcaption>{$t("common.currentDraft")}</figcaption>
          <ThemePreview {tokens} label={$t("common.currentDraft")} />
        </figure>
        <figure class="split-side">
          <figcaption>{theme.name ?? $t("palette.imported")}</figcaption>
          <ThemePreview tokens={theme.tokens} label={$t("palette.importedTheme")} />
        </figure>
      </div>
      <button type="button" class="btn-apply" onclick={() => useImported(theme)}>
        {$t("palette.useTheme")}
      </button>
    </article>
  {/each}
</section>
