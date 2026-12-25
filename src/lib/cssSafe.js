/**
 * CSS-safe interpolation helpers (audit V13). Values coming from
 * drafts, imported files or backend reports are never interpolated
 * into a style attribute unchecked: colors must be #RRGGBB[AA],
 * numbers finite and clamped, font families free of CSS
 * metacharacters. Anything else falls back.
 */

export function safeColor(value, fallback = "#888888") {
  return typeof value === "string" && /^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(value)
    ? value
    : fallback;
}

export function safeNumber(value, min, max, fallback) {
  const n = typeof value === "number" ? value : Number(value);
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, n));
}

export function safeFontFamily(value, fallback = "sans-serif") {
  if (typeof value !== "string") return fallback;
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > 128) return fallback;
  if (/[;{}()<>\"'\\/=]/.test(trimmed)) return fallback;
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f]/.test(trimmed)) return fallback;
  return trimmed;
}
