<script lang="ts">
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
        `Exported to ${report.destDir}: ` +
        (report.written.length
          ? `wrote ${report.written.join(", ")}`
          : "nothing to write") +
        (report.transactionId ? `; transaction ${report.transactionId}` : "") +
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
  <h2 id="palette-studio-heading">Palette &amp; Variants</h2>
  <p>
    Generate a palette from a wallpaper, an offline palette or dominant
    colors, switch the whole token set between dark and light, and
    export declarative formats. Applying here only replaces the draft —
    saving and exporting still go through the reviewed plan/apply
    pipeline, and Studio restyles itself from the draft immediately.
  </p>
  {#if catalogError}
    <p class="status-error" role="alert">Palette catalog unavailable: {catalogError}</p>
  {/if}

  <h3>Dark / light</h3>
  <p>
    One switch specialises every color atomically; typography, shape,
    spacing and effects stay untouched. The variant you are on is kept
    verbatim — the other side of the split is derived from its accent
    hues.
  </p>
  {#if variantError}
    <p class="status-error" role="alert">{variantError}</p>
  {/if}
  <div class="segmented segmented-large" role="group" aria-label="Theme variant">
    <button
      type="button"
      class={{ active: currentVariant === "dark" }}
      aria-pressed={currentVariant === "dark"}
      disabled={!inDesktopShell || variantBusy}
      onclick={() => void switchVariant("dark")}
    >
      Dark
    </button>
    <button
      type="button"
      class={{ active: currentVariant === "light" }}
      aria-pressed={currentVariant === "light"}
      disabled={!inDesktopShell || variantBusy}
      onclick={() => void switchVariant("light")}
    >
      Light
    </button>
  </div>
  {#if pair}
    <div class="split-preview palette-split">
      <figure class="split-side">
        <figcaption>
          Dark{pair.sourceVariant === "dark" ? " — yours" : " — derived"}
        </figcaption>
        <ThemePreview tokens={pair.dark} label="Dark variant" />
      </figure>
      <figure class="split-side">
        <figcaption>
          Light{pair.sourceVariant === "light" ? " — yours" : " — derived"}
        </figcaption>
        <ThemePreview tokens={pair.light} label="Light variant" />
      </figure>
    </div>
  {/if}

  <h3>Generate from…</h3>
  {#if catalog}
    <div class="mode-grid" role="radiogroup" aria-label="Palette generation mode">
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

  <div class="segmented" role="group" aria-label="Palette source">
    <button
      type="button"
      class={{ active: source === "wallpaper" }}
      aria-pressed={source === "wallpaper"}
      onclick={() => (source = "wallpaper")}
    >
      Wallpaper
    </button>
    <button
      type="button"
      class={{ active: source === "offline" }}
      aria-pressed={source === "offline"}
      onclick={() => (source = "offline")}
    >
      Offline palettes
    </button>
    <button
      type="button"
      class={{ active: source === "seeds" }}
      aria-pressed={source === "seeds"}
      onclick={() => (source = "seeds")}
    >
      Dominant colors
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
        Wallpaper image path (read-only; never copied into the project)
        <input
          bind:value={wallpaperPath}
          required
          placeholder="~/Pictures/wallpaper.png"
          autocomplete="off"
        />
      </label>
      {#if catalog}
        <p class="muted">{catalog.imageLimits}</p>
      {/if}
      <button type="submit" disabled={generateBusy || !inDesktopShell}>
        {generateBusy ? "Sampling…" : "Generate palette"}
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
        Built-in seed colors, invented for Studio — no downloads, no
        external assets, works fully offline.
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
                aria-label="Seed color {index + 1} picker"
                oninput={(e) => (seedInputs[index] = e.currentTarget.value)}
              />
              <input
                type="text"
                bind:value={seedInputs[index]}
                aria-label="Seed color {index + 1} hex value"
                autocomplete="off"
                spellcheck="false"
              />
            </span>
          </label>
        {/each}
      </div>
      <p class="muted">
        The path for JPEG/WebP wallpapers Studio does not decode: enter
        the image's dominant colors and generate from them.
      </p>
      <button type="submit" disabled={generateBusy || !inDesktopShell}>
        {generateBusy ? "Generating…" : "Generate palette"}
      </button>
    </form>
  {/if}

  {#if generated}
    <h4>
      {generated.modeLabel} palette
      <span class="muted">from {generated.source}</span>
    </h4>
    <div class="seed-strip seed-strip-large" aria-label="Seed colors">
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
        <figcaption>Before — current draft</figcaption>
        <ThemePreview {tokens} label="Before" />
      </figure>
      <figure class="split-side">
        <figcaption>After — {generated.modeLabel}</figcaption>
        <ThemePreview tokens={generated.tokens} label="After" />
      </figure>
    </div>
    <ul class="contrast-list" aria-label="Contrast checks">
      {#each generated.contrast as check (check.pair)}
        <li>
          <code>{check.pair}</code> {check.ratio.toFixed(2)}:1
          <span class={check.passesAa ? "status-ok" : "muted"}>
            {check.passesAa ? "AA" : "below AA (large/UI role)"}
          </span>
        </li>
      {/each}
    </ul>
    <div class="capture-actions">
      <button type="button" class="btn-apply" onclick={useGenerated}>
        Use this palette
      </button>
      <button type="button" onclick={() => (generated = null)}>Discard</button>
    </div>
    <p class="muted">
      Using it restyles Studio and every adapter export from the new
      draft; nothing is written until you save the project or apply an
      export plan.
    </p>
  {/if}

  <h3>Export formats</h3>
  <p>
    Declarative interchange files rendered from all 29 tokens, written
    only into a directory you choose through the transactional
    pipeline.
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
      Export directory
      <input
        bind:value={formatDest}
        required
        placeholder="~/exports/my-theme"
        autocomplete="off"
      />
    </label>
    <button type="submit" disabled={formatBusy || !inDesktopShell}>
      {formatBusy ? "Working…" : "Plan format export"}
    </button>
  </form>
  {#if formatPlan}
    <h4>Export plan for <code>{formatPlan.destDir}</code></h4>
    {#each formatPlan.warnings ?? [] as warning (warning)}
      <p class="status-warning" role="note">{warning}</p>
    {/each}
    <ul aria-label="Planned format export files">
      {#each formatPlan.files as file (file.relativePath)}
        <li>
          <code>{file.relativePath}</code> — {file.action}
          <span class="muted">(sha256 {file.contentHash.slice(0, 12)}…)</span>
        </li>
      {/each}
    </ul>
    {#if formatPlanStale}
      <p class="status-warning" role="alert">
        Tokens or destination changed since planning — plan again before
        applying.
      </p>
    {/if}
    {#if formatNeedsApproval}
      <label class="approve">
        <input type="checkbox" bind:checked={formatApprove} />
        I approve replacing the existing files listed above.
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
      {formatBusy ? "Applying…" : "Apply format export"}
    </button>
  {/if}

  <h3>Import theme</h3>
  <p>
    Paste a <code>presets.json</code>, <code>colors.json</code> or base16
    scheme. Imports are appearance only — documents carrying commands
    are refused — and missing tokens are filled from the current draft
    and reported.
  </p>
  <div class="segmented" role="group" aria-label="Import format">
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
      {importKind === "base16" ? "Scheme YAML" : "Document JSON"}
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
      {importBusy ? "Reading…" : "Read import"}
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
          <figcaption>Current draft</figcaption>
          <ThemePreview {tokens} label="Current draft" />
        </figure>
        <figure class="split-side">
          <figcaption>{theme.name ?? "Imported"}</figcaption>
          <ThemePreview tokens={theme.tokens} label="Imported theme" />
        </figure>
      </div>
      <button type="button" class="btn-apply" onclick={() => useImported(theme)}>
        Use this theme
      </button>
    </article>
  {/each}
</section>
