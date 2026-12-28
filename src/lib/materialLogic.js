/**
 * Pure material logic for the Studio material chapter
 * (Milestone T): glass and motion presets, WCAG readability of
 * text over glass, capability fallbacks (no backdrop blur,
 * gaming, reduced motion) and CSS values built only from
 * validated numbers and hex colours — foreign text from drafts
 * or imports is never interpolated into a style.
 */

function finite(value, fallback) {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function clamp(value, min, max) {
  return Math.min(max, Math.max(min, value));
}

function clamp01(value, fallback) {
  return clamp(finite(value, fallback), 0, 1);
}

/** Format a validated number for CSS, at most 3 decimals. */
function cssNumber(value) {
  return String(Math.round(value * 1000) / 1000);
}

/**
 * Glass presets. opacity / tintStrength / rim / noise / glow are
 * 0..1, blur and radius are px in 0..64, tint is a #RRGGBB hex.
 * `opacity` is the alpha of the tint layer; `tintStrength` drives
 * the backdrop saturation boost, so the composited colour always
 * matches the rendered background.
 */
export const GLASS_PRESETS = Object.freeze({
  milky: Object.freeze({
    opacity: 0.62,
    blur: 24,
    tint: "#f4f6f8",
    tintStrength: 0.35,
    rim: 0.55,
    noise: 0.08,
    glow: 0.25,
    radius: 20,
  }),
  dark: Object.freeze({
    opacity: 0.72,
    blur: 28,
    tint: "#10141c",
    tintStrength: 0.45,
    rim: 0.4,
    noise: 0.06,
    glow: 0.35,
    radius: 20,
  }),
  "light-table": Object.freeze({
    opacity: 0.88,
    blur: 12,
    tint: "#f7f3ea",
    tintStrength: 0.2,
    rim: 0.3,
    noise: 0.04,
    glow: 0.12,
    radius: 14,
  }),
});

/** Spring motion presets; `none` is fully still. */
export const MOTION_PRESETS = Object.freeze({
  calm: Object.freeze({ stiffness: 120, damping: 20, mass: 1, durationMs: 420 }),
  spring: Object.freeze({ stiffness: 180, damping: 14, mass: 1, durationMs: 520 }),
  snappy: Object.freeze({ stiffness: 320, damping: 28, mass: 1, durationMs: 240 }),
  none: Object.freeze({ stiffness: 0, damping: 0, mass: 1, durationMs: 0 }),
});

/** "#RGB" / "#RRGGBB" (the # is optional) -> { r, g, b }, else null. */
export function hexToRgb(hex) {
  if (typeof hex !== "string") return null;
  const match = /^#?([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.exec(hex.trim());
  if (!match) return null;
  let digits = match[1];
  if (digits.length === 3) digits = [...digits].map((d) => d + d).join("");
  const value = parseInt(digits, 16);
  return { r: (value >> 16) & 0xff, g: (value >> 8) & 0xff, b: value & 0xff };
}

/** rgbToHex(r, g, b) or rgbToHex({ r, g, b }) -> "#rrggbb". */
export function rgbToHex(r, g, b) {
  const rgb = r && typeof r === "object" ? r : { r, g, b };
  const channel = (value) =>
    clamp(Math.round(finite(value, 0)), 0, 255)
      .toString(16)
      .padStart(2, "0");
  return `#${channel(rgb.r)}${channel(rgb.g)}${channel(rgb.b)}`;
}

function normalizeGlass(glass) {
  const base =
    typeof glass === "string" && GLASS_PRESETS[glass]
      ? GLASS_PRESETS[glass]
      : GLASS_PRESETS.milky;
  const input = glass && typeof glass === "object" ? glass : {};
  const tint = hexToRgb(input.tint);
  return {
    opacity: clamp01(input.opacity, base.opacity),
    blur: clamp(finite(input.blur, base.blur), 0, 64),
    tint: tint ? rgbToHex(tint) : base.tint,
    tintStrength: clamp01(input.tintStrength, base.tintStrength),
    rim: clamp01(input.rim, base.rim),
    noise: clamp01(input.noise, base.noise),
    glow: clamp01(input.glow, base.glow),
    radius: clamp(finite(input.radius, base.radius), 0, 64),
  };
}

function normalizeMotion(motion) {
  const base =
    typeof motion === "string" && MOTION_PRESETS[motion]
      ? MOTION_PRESETS[motion]
      : MOTION_PRESETS.calm;
  const input = motion && typeof motion === "object" ? motion : {};
  const normalized = {
    stiffness: Math.max(0, finite(input.stiffness, base.stiffness)),
    damping: Math.max(0, finite(input.damping, base.damping)),
    mass: Math.max(0.01, finite(input.mass, base.mass)),
    durationMs: Math.max(0, finite(input.durationMs, base.durationMs)),
  };
  if (input.reducedMotion === true) normalized.reducedMotion = true;
  if (input.gamingFallback === true) normalized.gamingFallback = true;
  return normalized;
}

/**
 * The colour the glass shows over a backdrop: the tint at
 * `opacity` alpha composited over the backdrop hex. An invalid
 * backdrop falls back to white.
 */
export function compositeOver(glass, backdropHex) {
  const g = normalizeGlass(glass);
  const tint = hexToRgb(g.tint);
  const backdrop = hexToRgb(backdropHex) ?? { r: 255, g: 255, b: 255 };
  const mix = (top, bottom) => top * g.opacity + bottom * (1 - g.opacity);
  return rgbToHex(mix(tint.r, backdrop.r), mix(tint.g, backdrop.g), mix(tint.b, backdrop.b));
}

/** WCAG relative luminance of a hex colour (or { r, g, b }), 0..1. */
export function relativeLuminance(color) {
  const rgb =
    color && typeof color === "object" ? color : hexToRgb(color);
  if (!rgb) return 0;
  const linear = (value) => {
    const channel = clamp(finite(value, 0), 0, 255) / 255;
    return channel <= 0.03928
      ? channel / 12.92
      : Math.pow((channel + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b);
}

/** WCAG contrast ratio between two colours, 1..21, order-free. */
export function contrastRatio(foreground, background) {
  const a = relativeLuminance(foreground);
  const b = relativeLuminance(background);
  const lighter = Math.max(a, b);
  const darker = Math.min(a, b);
  return (lighter + 0.05) / (darker + 0.05);
}

/**
 * Contrast of text on this glass over the two extreme backdrops —
 * pure white and pure black — with the WCAG AA verdict (>= 4.5)
 * for each. If both pass, the text stays readable over anything.
 */
export function readability(glass, textHex) {
  const overLight = contrastRatio(textHex, compositeOver(glass, "#ffffff"));
  const overDark = contrastRatio(textHex, compositeOver(glass, "#000000"));
  return {
    overLight,
    overDark,
    passesAaLight: overLight >= 4.5,
    passesAaDark: overDark >= 4.5,
  };
}

/**
 * Resolve a material ({ glass, motion }, each a preset name or a
 * partial object merged over the milky/calm defaults) against
 * runtime capabilities:
 * - no backdrop blur support: blur drops to 0, `blurDegraded`;
 * - gaming with the material's gamingFallback opt-in: blur drops
 *   to 0 and motion duration to 0;
 * - reducedMotion (on the material, the motion, or the options):
 *   motion duration drops to 0.
 * `motionDisabled` reports whether the effective motion is still.
 * The input is never mutated.
 */
export function resolveMaterial(material, options = {}) {
  const glass = normalizeGlass(material?.glass);
  const motion = normalizeMotion(material?.motion);
  const reducedMotion =
    material?.reducedMotion === true ||
    motion.reducedMotion === true ||
    options?.reducedMotion === true;
  const gamingFallback =
    material?.gamingFallback === true || motion.gamingFallback === true;

  let blurDegraded = false;
  if (options?.blurSupported === false && glass.blur > 0) {
    glass.blur = 0;
    blurDegraded = true;
  }
  if (options?.gaming === true && gamingFallback) {
    if (glass.blur > 0) blurDegraded = true;
    glass.blur = 0;
    motion.durationMs = 0;
  }
  if (reducedMotion) {
    motion.durationMs = 0;
    motion.reducedMotion = true;
  }
  return {
    glass,
    motion,
    blurDegraded,
    motionDisabled: motion.durationMs <= 0 || motion.stiffness <= 0,
  };
}

/**
 * CSS values for a glass surface as a style object. Every value is
 * built from the validated tint channels and clamped numbers, so
 * nothing foreign can break out of the declaration. Without blur
 * support (or with blur 0) the backdrop filter is "none" and the
 * translucent background carries the surface on its own.
 */
export function glassCss(glass, blurSupported = true) {
  const g = normalizeGlass(glass);
  const { r, g: green, b } = hexToRgb(g.tint);
  const backdropFilter =
    blurSupported === false || g.blur <= 0
      ? "none"
      : `blur(${cssNumber(g.blur)}px) saturate(${cssNumber(1 + g.tintStrength)})`;
  return {
    background: `rgba(${r}, ${green}, ${b}, ${cssNumber(g.opacity)})`,
    backdropFilter,
    borderRadius: `${cssNumber(g.radius)}px`,
    border: `1px solid rgba(255, 255, 255, ${cssNumber(g.rim * 0.35)})`,
    boxShadow:
      `inset 0 1px 0 rgba(255, 255, 255, ${cssNumber(g.rim * 0.45)}), ` +
      `0 12px 40px rgba(${r}, ${green}, ${b}, ${cssNumber(g.glow * 0.35)})`,
    "--scarlix-glass-noise": cssNumber(g.noise),
  };
}

/**
 * CSS easing approximating the spring: stiffness sets how fast it
 * starts, the damping ratio sets the overshoot (an underdamped
 * spring overshoots past 1, a critically damped one does not).
 * Still motion — the `none` preset, zero duration or stiffness,
 * or reduced motion — is "linear".
 */
export function springEasing(motion) {
  const m = normalizeMotion(motion);
  if (m.reducedMotion === true || m.durationMs <= 0 || m.stiffness <= 0) {
    return "linear";
  }
  const zeta = m.damping / (2 * Math.sqrt(m.stiffness * m.mass));
  const overshoot =
    zeta < 1
      ? Math.min(0.6, Math.exp((-Math.PI * zeta) / Math.sqrt(1 - zeta * zeta)))
      : 0;
  const x1 = clamp(90 / (m.stiffness + 180), 0.08, 0.45);
  const y1 = 1 + overshoot * 1.8;
  const x2 = clamp(0.55 + 0.3 * zeta, 0.55, 0.95);
  return `cubic-bezier(${cssNumber(x1)}, ${cssNumber(y1)}, ${cssNumber(x2)}, 1)`;
}
