<script lang="ts">
  import { untrack } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import {
    dotfilesApply,
    dotfilesPlan,
    presetExport,
    presetGalleryScan,
    presetImport,
    presetInstallApply,
    presetInstallPlan,
  } from "./api";
  import ApplyTransaction from "./ApplyTransaction.svelte";
  import { filterPresetCards, HUE_FAMILIES, suggestPresetId } from "./presetLogic.js";
  import type {
    CommandError,
    DotfilesPlan,
    DotfilesReport,
    InstallPlan,
    PresetCard,
    PresetMeta,
    ProjectManifest,
    RiceProject,
    ThemeTokens,
  } from "./types";

  interface Props {
    draft: RiceProject;
    tokens: ThemeTokens | null;
    manifest: ProjectManifest | null;
    inDesktopShell: boolean;
    onTry: (rice: RiceProject, tokens: ThemeTokens) => void;
  }
  let { draft, tokens, manifest, inDesktopShell, onTry }: Props = $props();

  // Preset package, gallery and dotfiles export (Milestone Q).
  // Presets are appearance data only: export must pass the
  // allowlist validator, Try loads a draft, Install validates
  // first. The wallpaper preview is a local file read in the
  // browser; it is never uploaded or bundled.
  let metaId = $state(untrack(() => suggestPresetId(draft.name)));
  let metaName = $state(untrack(() => draft.name));
  let metaVersion = $state(untrack(() => manifest?.project.version ?? "1.0.0"));
  let metaAuthor = $state(untrack(() => manifest?.project.authors?.[0]?.name ?? ""));
  let metaLicense = $state(untrack(() => manifest?.project.license ?? ""));
  let metaDescription = $state(untrack(() => manifest?.project.description ?? ""));
  let presetDest = $state("~/scarlix-presets/my-rice.tar.gz");
  let approvePresetOverwrite = $state(false);
  let signAs = $state("");

  let gallerySources = $state("~/scarlix-presets");
  let cards = $state<PresetCard[]>([]);
  let galleryWarnings = $state<string[]>([]);
  let query = $state("");
  let hueFamily = $state<string>("");
  let darkness = $state<string>("");
  let validOnly = $state(false);
  let wallpaperUrl = $state("");
  let installRoot = $state("~/scarlix-presets/library");
  let installPlan = $state<InstallPlan | null>(null);
  let approveInstallOverwrite = $state(false);

  let dotfilesDest = $state("~/dotfiles-scarlix");
  let approveDotfilesOverwrite = $state(false);
  let gitInit = $state(false);
  let dotPlan = $state<DotfilesPlan | null>(null);
  let dotReport = $state<DotfilesReport | null>(null);

  let busy = $state(false);
  let error = $state("");
  let notice = $state("");

  const visibleCards = $derived(
    filterPresetCards(cards, {
      query,
      hueFamily: hueFamily || null,
      darkOnly: darkness === "" ? null : darkness === "dark",
      validOnly,
    }),
  );

  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void installRoot;
    untrack(() => {
      if (installPlan) {
        installPlan = null;
        approveInstallOverwrite = false;
      }
    });
  });
  // Changing a plan input invalidates the plan and its approval
  // (audit V13): apply must never run against a stale destination.
  $effect(() => {
    void dotfilesDest;
    untrack(() => {
      if (dotPlan) {
        dotPlan = null;
        approveDotfilesOverwrite = false;
      }
    });
  });

  function clone<T>(value: T): T {
    return JSON.parse(JSON.stringify(value)) as T;
  }

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") {
      const list = (err.issues ?? []).map((i) => `${i.path}: ${i.message}`).join("; ");
      return list ? `${err.message} — ${list}` : err.message;
    }
    return String(e);
  }

  function currentMeta(): PresetMeta {
    return {
      format: "scarlix.preset",
      formatVersion: "1.0.0",
      id: metaId.trim(),
      name: metaName.trim(),
      version: metaVersion.trim(),
      author: metaAuthor.trim(),
      license: metaLicense.trim(),
      description: metaDescription.trim() || null,
      dependencies: ["scarlix.noctalia", "scarlix.niri"],
    };
  }

  async function run(action: () => Promise<void>) {
    if (!inDesktopShell) {
      error = "Preset actions need the desktop shell.";
      return;
    }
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

  function exportPreset() {
    void run(async () => {
      if (!tokens) throw new Error("Load theme tokens first.");
      const report = await presetExport(
        currentMeta(),
        clone(draft),
        clone(tokens),
        presetDest,
        approvePresetOverwrite,
        signAs.trim() || null,
      );
      notice = `Preset exported to ${report.archivePath} (${report.archiveSize} bytes, allowlist validation passed, license: ${report.validation.licenseAudit}).`;
    });
  }

  function scanGallery() {
    void run(async () => {
      const sources = gallerySources.split(",").map((s) => s.trim()).filter(Boolean);
      const scan = await presetGalleryScan(sources);
      cards = scan.cards;
      galleryWarnings = scan.warnings;
      notice = `Gallery: ${scan.cards.length} preset(s) found locally. Nothing was downloaded.`;
    });
  }

  function onWallpaper(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    if (wallpaperUrl) URL.revokeObjectURL(wallpaperUrl);
    wallpaperUrl = URL.createObjectURL(file);
  }

  function tryCard(card: PresetCard) {
    void run(async () => {
      const imported = await presetImport(card.sourcePath);
      onTry(imported.rice, imported.tokens);
      notice = `Trying “${imported.meta.name}” as a draft. Your desktop did not change; revert from the draft controls.`;
    });
  }

  function planInstall(card: PresetCard) {
    void run(async () => {
      installPlan = await presetInstallPlan(card.sourcePath, installRoot);
      notice = `Install plan ready for ${installPlan.manifest.name} → ${installPlan.installDir}.`;
    });
  }

  function applyInstall() {
    void run(async () => {
      if (!installPlan) return;
      const report = await presetInstallApply(clone(installPlan), approveInstallOverwrite);
      notice = `Installed into ${report.installDir} (${report.written.length} file(s), transactional).`;
      installPlan = null;
    });
  }

  function planDotfiles() {
    void run(async () => {
      if (!tokens) throw new Error("Load theme tokens first.");
      dotPlan = await dotfilesPlan(
        currentMeta(),
        clone(draft),
        clone(tokens),
        dotfilesDest,
        approveDotfilesOverwrite,
      );
      dotReport = null;
    });
  }

  function applyDotfiles() {
    void run(async () => {
      if (!tokens) throw new Error("Load theme tokens first.");
      dotReport = await dotfilesApply(
        currentMeta(),
        clone(draft),
        clone(tokens),
        dotfilesDest,
        approveDotfilesOverwrite,
        gitInit,
      );
      notice = `Dotfiles written: ${dotReport.written.length} file(s)${dotReport.gitInitialized ? ", git initialized locally (no commit, no push)" : ""}.`;
    });
  }
</script>

<div class="preset-studio">
  <h3>Preset package</h3>
  <p class="muted small">
    Share this rice as data only — no code, no scripts, no personal paths.
    Export is sanitized and must pass the allowlist validator; a license is
    required. Signing is optional (HMAC key from the environment, never stored).
  </p>
  <div class="grid-2">
    <label>Name <input bind:value={metaName} /></label>
    <label>Id (reverse domain) <input bind:value={metaId} /></label>
    <label>Version <input bind:value={metaVersion} /></label>
    <label>Author <input bind:value={metaAuthor} placeholder="Your name" /></label>
    <label>License (SPDX) <input bind:value={metaLicense} placeholder="MIT" /></label>
    <label>Sign as (optional) <input bind:value={signAs} placeholder="signer label" /></label>
  </div>
  <label>Description <input bind:value={metaDescription} /></label>
  <label>Destination file <input bind:value={presetDest} /></label>
  <div class="row">
    <button class="primary apply" onclick={exportPreset} disabled={busy}>Export preset</button>
    <label class="check">
      <input type="checkbox" bind:checked={approvePresetOverwrite} /> Replace existing file
    </label>
  </div>

  <h3>Gallery</h3>
  <p class="muted small">
    Local preset packages only — nothing is downloaded. Preview cards on your
    own wallpaper (read locally, never uploaded). Try loads a draft; Install
    validates first and writes transactionally into a library folder.
  </p>
  <div class="row">
    <label class="grow">Sources (comma-separated folders/files)
      <input bind:value={gallerySources} />
    </label>
    <button onclick={scanGallery} disabled={busy}>Scan gallery</button>
  </div>
  <div class="row">
    <label class="grow">Search <input bind:value={query} placeholder="name, author, license…" /></label>
    <label>Color
      <select bind:value={hueFamily}>
        <option value="">All colors</option>
        {#each HUE_FAMILIES as hue}<option value={hue}>{hue}</option>{/each}
      </select>
    </label>
    <label>Variant
      <select bind:value={darkness}>
        <option value="">Dark + light</option>
        <option value="dark">Dark</option>
        <option value="light">Light</option>
      </select>
    </label>
    <label class="check"><input type="checkbox" bind:checked={validOnly} /> Valid only</label>
    <label>Wallpaper preview
      <input type="file" accept="image/*" onchange={onWallpaper} />
    </label>
  </div>
  {#each galleryWarnings as warning}<p class="muted small">{warning}</p>{/each}
  <div class="cards">
    {#each visibleCards as card (card.sourcePath)}
      <article class={["card", !card.valid && "invalid"]}>
        <div
          class="card-plate"
          style={wallpaperUrl
            ? `background-image:url("${wallpaperUrl.startsWith("blob:") ? wallpaperUrl : ""}");background-size:cover;background-position:center`
            : `background:linear-gradient(135deg, ${safeColor(card.palette[0], "#111111")}, ${safeColor(card.palette[3], "#555555")})`}
        >
          <div
            class="card-bar pos-{card.barPosition}"
            style="background:{safeColor(card.palette[1], '#222222')};color:{safeColor(card.palette[6], '#eeeeee')};border-color:{safeColor(card.palette[3], '#888888')}"
          >
            <span>●</span><span>{card.meta.name}</span><span>{card.barForm}</span>
          </div>
          <div class="swatches">
            {#each card.palette as color}<i style="background:{safeColor(color)}"></i>{/each}
          </div>
        </div>
        <h4>{card.meta.name} <small>{card.meta.version}</small></h4>
        <p class="muted small">
          {card.meta.author} · {card.meta.license} ({card.licenseAudit}) ·
          {card.meta.isDark === null ? "variant unknown" : card.meta.isDark ? "dark" : "light"} ·
          {card.widgetCount} widgets · {card.keybindCount} keybinds · trust: {card.trust}
        </p>
        {#if card.meta.description}<p class="small">{card.meta.description}</p>{/if}
        {#each card.findings.filter((f) => f.severity !== "info") as finding}
          <p class={["small", finding.severity === "fail" && "fail"]}>
            {finding.severity}: {finding.path} — {finding.message}
          </p>
        {/each}
        <div class="row">
          <button onclick={() => tryCard(card)} disabled={busy || !card.valid}>Try draft</button>
          <button onclick={() => planInstall(card)} disabled={busy || !card.valid}>Install…</button>
        </div>
      </article>
    {/each}
  </div>
  {#if cards.length > 0 && visibleCards.length === 0}
    <p class="muted small">No presets match the filter.</p>
  {/if}
  <label>Install library folder <input bind:value={installRoot} /></label>
  {#if installPlan}
    <ul class="plan-files">
      {#each installPlan.files as file}
        <li><code>{file.path}</code> <span class="chip">{file.action}</span></li>
      {/each}
    </ul>
    <div class="row">
      <button class="primary apply" onclick={applyInstall} disabled={busy}>Apply install</button>
      <label class="check">
        <input type="checkbox" bind:checked={approveInstallOverwrite} />
        Replace existing files (backup + undo stay available)
      </label>
    </div>
  {/if}

  <h3>Export to dotfiles</h3>
  <p class="muted small">
    Generates a local dotfiles folder (rice model, tokens, preset metadata,
    Noctalia TOML, niri KDL, README with include lines). Differing files are
    written as <code>.new</code> unless overwrite is approved. Git init is
    explicit and local only — never a commit or push.
  </p>
  <label>Destination folder <input bind:value={dotfilesDest} /></label>
  <div class="row">
    <button onclick={planDotfiles} disabled={busy}>Plan dotfiles</button>
    {#if dotPlan}
      <button class="primary apply" onclick={applyDotfiles} disabled={busy}>Apply dotfiles</button>
    {/if}
    <label class="check">
      <input type="checkbox" bind:checked={approveDotfilesOverwrite} /> Overwrite differing files
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={gitInit} /> git init (local only)
    </label>
  </div>
  {#if dotPlan}
    <ul class="plan-files">
      {#each dotPlan.entries as entry}
        <li><code>{entry.path}</code> <span class="chip">{entry.action}</span></li>
      {/each}
    </ul>
    {#each dotPlan.warnings as warning}<p class="muted small">{warning}</p>{/each}
  {/if}
  {#if dotReport}
    <p class="notice">
      Wrote {dotReport.written.length} file(s) to {dotReport.destDir}
      ({dotReport.unchanged.length} unchanged).
    </p>
    <ApplyTransaction
      destDir={dotReport.destDir}
      transactionId={dotReport.transactionId}
      backupDir={dotReport.backupDir}
      {inDesktopShell}
    />
  {/if}

  {#if error}<p class="error">{error}</p>{/if}
  {#if notice}<p class="notice">{notice}</p>{/if}
</div>

<style>
  .preset-studio { display: grid; gap: 0.7rem; }
  .preset-studio h3 { margin: 0.6rem 0 0; }
  .grid-2 { display: grid; grid-template-columns: 1fr 1fr; gap: 0.6rem; }
  @media (max-width: 720px) { .grid-2 { grid-template-columns: 1fr; } }
  .row { display: flex; gap: 0.6rem; align-items: end; flex-wrap: wrap; }
  .grow { flex: 1; min-width: 12rem; }
  label { display: grid; gap: 0.25rem; }
  .check { display: inline-flex; align-items: center; gap: 0.4rem; }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 0.9rem; }
  .card {
    border: 1px solid var(--studio-border);
    border-radius: 18px;
    padding: 0.8rem;
    background: var(--studio-surface);
    display: grid;
    gap: 0.45rem;
    align-content: start;
  }
  .card.invalid { opacity: 0.75; border-style: dashed; }
  .card h4 { margin: 0; }
  .card-plate {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: 14px;
    overflow: hidden;
    border: 1px solid var(--studio-border);
  }
  .card-bar {
    position: absolute;
    left: 0.6rem;
    right: 0.6rem;
    display: flex;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.35rem 0.6rem;
    border: 1px solid;
    border-radius: 999px;
    font-size: 0.75rem;
    backdrop-filter: blur(12px);
  }
  .card-bar.pos-top { top: 0.6rem; }
  .card-bar.pos-bottom { bottom: 0.6rem; }
  .card-bar.pos-left, .card-bar.pos-right { left: 0.6rem; right: auto; top: 0.6rem; bottom: 0.6rem; flex-direction: column; }
  .card-bar.pos-right { left: auto; right: 0.6rem; }
  .swatches { position: absolute; left: 0.6rem; bottom: 0.6rem; display: flex; gap: 0.25rem; }
  .pos-bottom ~ .swatches { bottom: auto; top: 0.6rem; }
  .swatches i { width: 1rem; height: 1rem; border-radius: 50%; border: 1px solid rgb(255 255 255 / 0.35); }
  .plan-files { margin: 0; padding-left: 1.1rem; display: grid; gap: 0.25rem; }
  .chip {
    font-size: 0.72rem;
    padding: 0.1rem 0.45rem;
    border-radius: 999px;
    border: 1px solid var(--studio-border);
  }
  .fail { color: var(--studio-error, #e5534b); }
  .error { color: var(--studio-error, #e5534b); }
</style>
