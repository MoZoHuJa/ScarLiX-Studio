import { test } from "node:test";
import assert from "node:assert/strict";
import {
  applyScene,
  captureScene,
  interpolateState,
  surfaceTemplates,
  syncConflicts,
  synchronizedWidgets,
  toggleGlass,
} from "../src/lib/morphLogic.js";
import {
  applyBlueprint,
  blueprintActiveContent,
  blueprintDiff,
  hexToOklab,
  oklabDistance,
  oklabToHex,
  paletteFromSamples,
} from "../src/lib/blueprintLogic.js";

test("surface templates sync the media widget", () => {
  const surfaces = surfaceTemplates();
  const groups = synchronizedWidgets(surfaces);
  assert.equal(groups.get("media").length, 2);
  assert.deepEqual(syncConflicts(surfaces), []);
  surfaces[2].widgets[0].widget = "clock";
  assert.deepEqual(syncConflicts(surfaces), ["media"]);
});

test("morph interpolation clamps", () => {
  const a = { width: 100, height: 40, radius: 20 };
  const b = { width: 300, height: 140, radius: 30 };
  assert.equal(interpolateState(a, b, 0.5).width, 200);
  assert.equal(interpolateState(a, b, 2).width, 300);
  assert.equal(interpolateState(a, b, NaN).width, 100);
});

test("glass toggle restores exactly", () => {
  const current = {
    glass: { preset: "dark", opacity: 0.72, blur: 28, tint: "#10141c", radius: 20 },
    motion: { preset: "spring" },
  };
  const off = toggleGlass({ glassSaved: null }, current);
  assert.equal(off.glassOn, false);
  assert.equal(off.material.glass.opacity, 1);
  assert.equal(off.material.glass.blur, 0);
  const on = toggleGlass(off.state, off.material);
  assert.equal(on.glassOn, true);
  assert.deepEqual(on.material, current);
});

test("scene capture and apply roundtrip", () => {
  const surfaces = surfaceTemplates();
  const captured = captureScene([], "focus", "Focus", surfaces, null);
  assert.equal(captured.error, undefined);
  assert.equal(captureScene(captured.scenes, "focus", "Again", [], null).error, "duplicate");
  const applied = applyScene(captured.scenes, "focus");
  assert.equal(applied.surfaces.length, 3);
  assert.equal(applyScene(captured.scenes, "nope").error, "unknown-scene");
});

const SAMPLES = [
  { hex: "#101018", weight: 0.5 },
  { hex: "#181828", weight: 0.2 },
  { hex: "#7c5cff", weight: 0.15 },
  { hex: "#2ee6c8", weight: 0.1 },
  { hex: "#f2f2f5", weight: 0.05 },
];

test("oklab roundtrip is close", () => {
  for (const hex of ["#7c5cff", "#2ee6c8", "#101018", "#ff8800"]) {
    const back = oklabToHex(hexToOklab(hex));
    assert.ok(oklabDistance(hexToOklab(hex), hexToOklab(back)) < 0.01, `${hex} -> ${back}`);
  }
});

test("palette generation is deterministic and keeps locks", () => {
  const locks = [{ role: "accent", hex: "#ff8800" }];
  const a = paletteFromSamples(SAMPLES, locks, 6).palette;
  const b = paletteFromSamples(SAMPLES, locks, 6).palette;
  assert.deepEqual(a, b);
  assert.deepEqual(a[0], locks[0]);
  assert.equal(a.length, 6);
  assert.ok(hexToOklab(a[1].hex).l < 0.35);
});

test("blueprint diff marks overrides and apply preserves them", () => {
  const current = [
    { role: "accent", hex: "#ff8800", locked: true },
    { role: "color1", hex: "#000000" },
  ];
  const blueprint = {
    palette: [
      { role: "accent", hex: "#7c5cff" },
      { role: "color1", hex: "#101018" },
    ],
  };
  const diff = blueprintDiff(current, blueprint, ["accent"]);
  assert.equal(diff.find((c) => c.field === "palette.accent").protected, true);
  const applied = applyBlueprint(current, blueprint, ["accent"]);
  assert.equal(applied.find((c) => c.role === "accent").hex, "#ff8800");
  assert.equal(applied.find((c) => c.role === "color1").hex, "#101018");
});

test("blueprint active content is rejected", () => {
  assert.equal(blueprintActiveContent({ name: "Violet", credits: "by Morena" }), false);
  assert.equal(blueprintActiveContent({ credits: "see https://example.com" }), true);
  assert.equal(blueprintActiveContent({ wallpaperName: "../etc/passwd" }), true);
});
