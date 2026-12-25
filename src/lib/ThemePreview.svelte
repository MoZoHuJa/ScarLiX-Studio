<script lang="ts">
  import { t } from "./i18n";
  import type { ThemeTokens } from "./types";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";

  interface Props {
    tokens: ThemeTokens;
    label: string;
  }
  let { tokens, label }: Props = $props();

  const style = $derived(
    [
      `--preview-background: ${tokens.colors.background ?? "#10131c"}`,
      `--preview-surface: ${tokens.colors.surface ?? "#191e2b"}`,
      `--preview-surface-elevated: ${tokens.colors.surfaceElevated ?? "#242b3b"}`,
      `--preview-primary: ${tokens.colors.primary ?? "#9b87ff"}`,
      `--preview-secondary: ${tokens.colors.secondary ?? "#59d6d1"}`,
      `--preview-accent: ${tokens.colors.accent ?? "#f0b66a"}`,
      `--preview-text: ${tokens.colors.text ?? "#f1f1f8"}`,
      `--preview-text-muted: ${tokens.colors.textMuted ?? "#a7aec0"}`,
      `--preview-border: ${tokens.colors.border ?? "#343c50"}`,
      `--preview-success: ${tokens.colors.success ?? "#63c995"}`,
      `--preview-warning: ${tokens.colors.warning ?? "#e8b75a"}`,
      `--preview-danger: ${tokens.colors.danger ?? "#e47783"}`,
      `--preview-radius: ${tokens.shape?.radiusMedium ?? 10}px`,
      `--preview-radius-small: ${tokens.shape?.radiusSmall ?? 6}px`,
      `--preview-border-width: ${tokens.shape?.borderWidth ?? 1}px`,
      `--preview-spacing: ${tokens.spacing?.md ?? 12}px`,
      `--preview-font-size: ${tokens.typography?.sizeBase ?? 14}px`,
      `--preview-font-family: ${tokens.typography?.family ?? "sans-serif"}`,
      `--preview-panel-opacity: ${tokens.effects?.panelOpacity ?? 1}`,
    ].join("; "),
  );
</script>

<div class="preview" {style} role="img" aria-label="{label} theme preview">
  <div class="preview-panel">
    <span class="preview-dot preview-dot-primary"></span>
    <span class="preview-panel-title">{label}</span>
    <span class="preview-muted">12:30</span>
  </div>
  <div class="preview-card">
    <p class="preview-card-title">{$t("preview.calmDesktop")}</p>
    <p class="preview-muted">{$t("preview.panelsText")}</p>
    <div class="preview-buttons">
      <span class="preview-btn preview-btn-primary">{$t("common.apply")}</span>
      <span class="preview-btn preview-btn-secondary">{$t("common.preview")}</span>
      <span class="preview-btn preview-btn-accent">{$t("theme.accent")}</span>
    </div>
    <div class="preview-swatches" aria-hidden="true">
      <span style="background: {safeColor(tokens.colors.primary)}"></span>
      <span style="background: {safeColor(tokens.colors.secondary)}"></span>
      <span style="background: {safeColor(tokens.colors.accent)}"></span>
      <span style="background: {safeColor(tokens.colors.success)}"></span>
      <span style="background: {safeColor(tokens.colors.danger)}"></span>
    </div>
  </div>
</div>
