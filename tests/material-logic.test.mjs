import { test } from "node:test";
import assert from "node:assert/strict";
import {
  GLASS_PRESETS,
  MOTION_PRESETS,
  compositeOver,
  contrastRatio,
  glassCss,
  hexToRgb,
  readability,
  relativeLuminance,
  resolveMaterial,
  rgbToHex,
  springEasing,
} from "../src/lib/materialLogic.js";

test("glass presets stay inside their declared ranges", () => {
  assert.deepEqual(Object.keys(GLASS_PRESETS).sort(), ["dark", "light-table", "milky"]);
  for (const preset of Object.values(GLASS_PRESETS)) {
    for (const key of ["opacity", "tintStrength", "rim", "noise", "glow"]) {
      assert.ok(preset[key] >= 0 && preset[key] <= 1, `${key}=${preset[key]}`);
    }
    assert.ok(preset.blur >= 0 && preset.blur <= 64);
    assert.ok(preset.radius >= 0 && preset.radius <= 64);
    assert.match(preset.tint, /^#[0-9a-f]{6}$/);
    assert.ok(Object.isFrozen(preset));
  }
  // The three characters really differ: milky/light are pale, dark is not.
  assert.ok(relativeLuminance(GLASS_PRESETS.milky.tint) > 0.8);
  assert.ok(relativeLuminance(GLASS_PRESETS["light-table"].tint) > 0.8);
  assert.ok(relativeLuminance(GLASS_PRESETS.dark.tint) < 0.05);
});

test("motion presets carry spring parameters, none is still", () => {
  assert.deepEqual(Object.keys(MOTION_PRESETS).sort(), [
    "calm",
    "none",
    "snappy",
    "spring",
  ]);
  for (const [name, preset] of Object.entries(MOTION_PRESETS)) {
    assert.ok(preset.mass > 0, name);
    if (name === "none") {
      assert.equal(preset.durationMs, 0);
      assert.equal(preset.stiffness, 0);
    } else {
      assert.ok(preset.stiffness > 0 && preset.damping > 0, name);
      assert.ok(preset.durationMs > 0, name);
    }
  }
  assert.ok(MOTION_PRESETS.snappy.durationMs < MOTION_PRESETS.calm.durationMs);
});

test("hexToRgb and rgbToHex round trip and reject junk", () => {
  assert.deepEqual(hexToRgb("#f4f6f8"), { r: 244, g: 246, b: 248 });
  assert.deepEqual(hexToRgb("#fff"), { r: 255, g: 255, b: 255 });
  assert.deepEqual(hexToRgb("10141c"), { r: 16, g: 20, b: 28 });
  assert.equal(hexToRgb("#12"), null);
  assert.equal(hexToRgb("red; }"), null);
  assert.equal(hexToRgb(42), null);
  assert.equal(hexToRgb(null), null);

  assert.equal(rgbToHex(244, 246, 248), "#f4f6f8");
  assert.equal(rgbToHex({ r: 16, g: 20, b: 28 }), "#10141c");
  assert.equal(rgbToHex(300, -5, 127.6), "#ff0080"); // clamped and rounded
  assert.equal(rgbToHex(hexToRgb("#3a7bd5")), "#3a7bd5");
});

test("compositeOver blends tint alpha over the backdrop", () => {
  assert.equal(compositeOver({ tint: "#000000", opacity: 0 }, "#ffffff"), "#ffffff");
  assert.equal(compositeOver({ tint: "#000000", opacity: 1 }, "#ffffff"), "#000000");
  assert.equal(compositeOver({ tint: "#000000", opacity: 0.5 }, "#ffffff"), "#808080");
  assert.equal(compositeOver("dark", "#000000"), compositeOver(GLASS_PRESETS.dark, "#000000"));
  // Invalid backdrop falls back to white; opacity is clamped.
  assert.equal(compositeOver({ tint: "#000000", opacity: 2 }, "junk"), "#000000");
});

test("relativeLuminance and contrastRatio follow WCAG", () => {
  assert.equal(relativeLuminance("#000000"), 0);
  assert.ok(Math.abs(relativeLuminance("#ffffff") - 1) < 1e-9);
  assert.ok(relativeLuminance("#808080") > 0.2 && relativeLuminance("#808080") < 0.25);

  assert.ok(Math.abs(contrastRatio("#000000", "#ffffff") - 21) < 1e-9);
  assert.ok(Math.abs(contrastRatio("#ffffff", "#000000") - 21) < 1e-9);
  assert.equal(contrastRatio("#3a7bd5", "#3a7bd5"), 1);
  assert.ok(contrastRatio("#000000", "#808080") < contrastRatio("#000000", "#ffffff"));
});

test("readability reports AA over light and dark backdrops", () => {
  const darkGlassWhiteText = readability("dark", "#ffffff");
  assert.equal(darkGlassWhiteText.passesAaLight, true);
  assert.equal(darkGlassWhiteText.passesAaDark, true);
  assert.ok(darkGlassWhiteText.overDark > darkGlassWhiteText.overLight);

  const milkyBlackText = readability("milky", "#000000");
  assert.equal(milkyBlackText.passesAaLight, true);
  assert.equal(milkyBlackText.passesAaDark, true);

  // White text on the pale light-table glass fails on both sides.
  const washedOut = readability("light-table", "#ffffff");
  assert.equal(washedOut.passesAaLight, false);
  assert.equal(washedOut.passesAaDark, false);
  assert.ok(washedOut.overLight < 4.5 && washedOut.overDark < 4.5);
});

test("resolveMaterial resolves presets and clamps partials", () => {
  const resolved = resolveMaterial(
    { glass: "dark", motion: "spring" },
    { blurSupported: true, gaming: false },
  );
  assert.deepEqual(resolved.glass, { ...GLASS_PRESETS.dark });
  assert.deepEqual(resolved.motion, { ...MOTION_PRESETS.spring });
  assert.equal(resolved.blurDegraded, false);
  assert.equal(resolved.motionDisabled, false);

  const clamped = resolveMaterial({
    glass: { opacity: 5, blur: 999, radius: -3, tint: "not-a-colour" },
    motion: { stiffness: -10, durationMs: -1 },
  });
  assert.equal(clamped.glass.opacity, 1);
  assert.equal(clamped.glass.blur, 64);
  assert.equal(clamped.glass.radius, 0);
  assert.equal(clamped.glass.tint, GLASS_PRESETS.milky.tint);
  assert.equal(clamped.motion.stiffness, 0);
  assert.equal(clamped.motionDisabled, true);

  // Defaults when nothing is given.
  const fallback = resolveMaterial(null);
  assert.deepEqual(fallback.glass, { ...GLASS_PRESETS.milky });
  assert.deepEqual(fallback.motion, { ...MOTION_PRESETS.calm });
});

test("resolveMaterial fallbacks: blur, gaming, reduced motion", () => {
  const noBlur = resolveMaterial(
    { glass: "milky", motion: "calm" },
    { blurSupported: false },
  );
  assert.equal(noBlur.glass.blur, 0);
  assert.equal(noBlur.blurDegraded, true);
  assert.equal(noBlur.motion.durationMs, MOTION_PRESETS.calm.durationMs);

  // Nothing to degrade when the glass never had blur.
  const alreadyFlat = resolveMaterial(
    { glass: { blur: 0 } },
    { blurSupported: false },
  );
  assert.equal(alreadyFlat.blurDegraded, false);

  // Gaming only bites with the material's gamingFallback opt-in.
  const gaming = resolveMaterial(
    { glass: "dark", motion: { ...MOTION_PRESETS.spring, gamingFallback: true } },
    { blurSupported: true, gaming: true },
  );
  assert.equal(gaming.glass.blur, 0);
  assert.equal(gaming.blurDegraded, true);
  assert.equal(gaming.motion.durationMs, 0);
  assert.equal(gaming.motionDisabled, true);

  const gamingNoOptIn = resolveMaterial(
    { glass: "dark", motion: "spring" },
    { blurSupported: true, gaming: true },
  );
  assert.equal(gamingNoOptIn.glass.blur, GLASS_PRESETS.dark.blur);
  assert.equal(gamingNoOptIn.motionDisabled, false);

  for (const material of [
    { motion: "spring", reducedMotion: true },
    { motion: { ...MOTION_PRESETS.spring, reducedMotion: true } },
  ]) {
    const reduced = resolveMaterial(material, { blurSupported: true });
    assert.equal(reduced.motion.durationMs, 0);
    assert.equal(reduced.motionDisabled, true);
    assert.equal(springEasing(reduced.motion), "linear");
  }
  const reducedViaOptions = resolveMaterial(
    { motion: "spring" },
    { reducedMotion: true },
  );
  assert.equal(reducedViaOptions.motion.durationMs, 0);

  // The `none` preset is still motion, and inputs are never mutated.
  const input = { glass: { ...GLASS_PRESETS.milky }, motion: "none" };
  const still = resolveMaterial(input, { blurSupported: false });
  assert.equal(still.motionDisabled, true);
  assert.equal(input.glass.blur, GLASS_PRESETS.milky.blur);
});

test("glassCss builds safe CSS values from validated inputs", () => {
  const css = glassCss("milky", true);
  assert.equal(css.background, "rgba(244, 246, 248, 0.62)");
  assert.equal(css.backdropFilter, "blur(24px) saturate(1.35)");
  assert.equal(css.borderRadius, "20px");
  assert.match(css.boxShadow, /inset 0 1px 0 rgba\(255, 255, 255, 0\.248\)/);
  assert.match(css.boxShadow, /0 12px 40px rgba\(244, 246, 248, 0\.088\)/);
  assert.equal(css["--scarlix-glass-noise"], "0.08");
  for (const value of Object.values(css)) assert.equal(typeof value, "string");

  assert.equal(glassCss("milky", false).backdropFilter, "none");
  assert.equal(glassCss({ blur: 0 }, true).backdropFilter, "none");

  // Foreign text can never reach the style: bad tint falls back,
  // numbers are clamped or defaulted, no metacharacters survive.
  const hostile = glassCss(
    {
      tint: "red; background: url(evil)",
      opacity: 99,
      blur: "24px); }",
      radius: -5,
      rim: NaN,
      glow: "x",
      noise: 7,
    },
    true,
  );
  assert.equal(hostile.background, "rgba(244, 246, 248, 1)");
  assert.equal(hostile.borderRadius, "0px");
  assert.equal(hostile["--scarlix-glass-noise"], "1");
  for (const value of Object.values(hostile)) {
    assert.ok(!/[;{}()]/.test(value.replace(/rgba?\([^)]*\)/g, "").replace(/blur\([^)]*\)/g, "").replace(/saturate\([^)]*\)/g, "")), value);
    assert.ok(!value.includes("url") && !value.includes("evil"), value);
  }
});

test("springEasing derives a cubic-bezier from the spring", () => {
  assert.equal(springEasing("none"), "linear");
  assert.equal(springEasing({ ...MOTION_PRESETS.spring, reducedMotion: true }), "linear");
  assert.equal(springEasing({ stiffness: 180, damping: 14, mass: 1, durationMs: 0 }), "linear");
  assert.equal(springEasing(null), springEasing("calm")); // default preset

  const parse = (easing) => {
    const match = /^cubic-bezier\(([^)]+)\)$/.exec(easing);
    assert.ok(match, easing);
    return match[1].split(",").map((part) => Number(part.trim()));
  };
  const calm = parse(springEasing("calm"));
  const spring = parse(springEasing("spring"));
  const snappy = parse(springEasing("snappy"));
  for (const points of [calm, spring, snappy]) {
    assert.equal(points.length, 4);
    assert.ok(points[0] >= 0 && points[0] <= 1);
    assert.ok(points[2] >= 0 && points[2] <= 1);
    assert.equal(points[3], 1);
  }
  // The underdamped spring overshoots; calm barely does.
  assert.ok(spring[1] > 1.1);
  assert.ok(calm[1] < spring[1]);
  // Higher stiffness starts faster (smaller first x).
  assert.ok(snappy[0] < calm[0]);

  // Critically/over-damped: no overshoot at all.
  const overdamped = parse(
    springEasing({ stiffness: 100, damping: 40, mass: 1, durationMs: 300 }),
  );
  assert.equal(overdamped[1], 1);
});
