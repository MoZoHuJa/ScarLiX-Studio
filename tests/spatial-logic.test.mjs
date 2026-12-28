import assert from "node:assert/strict";
import test from "node:test";
import {
  clampZoom,
  defaultSpatialLayer,
  effectiveAnimationMs,
  effectiveFps,
  planSpatialExport,
  semanticLevel,
  shaderState,
  validateSpatial,
} from "../src/lib/spatialLogic.js";

test("default spatial layer is valid", () => {
  assert.deepEqual(validateSpatial(defaultSpatialLayer()), []);
});

test("semantic zoom levels and clamping", () => {
  const { overview } = defaultSpatialLayer();
  assert.equal(semanticLevel(overview, 0.3), "cards");
  assert.equal(semanticLevel(overview, 0.8), "titles");
  assert.equal(semanticLevel(overview, 2), "live");
  assert.equal(clampZoom(overview, 99), 3);
  assert.equal(clampZoom(overview, Number.NaN), 0.8);
});

test("shader sleeps to exactly 0 fps", () => {
  const { shader } = defaultSpatialLayer();
  assert.equal(effectiveFps(shader, 0, false, false, false), 30);
  assert.equal(effectiveFps(shader, 60, false, false, false), 0);
  assert.equal(shaderState(shader, 600, false, false, false), "sleeping");
  assert.equal(shaderState(shader, 0, true, false, false), "off");
  assert.equal(shaderState(shader, 0, false, true, false), "off");
  assert.equal(shaderState(shader, 0, false, false, true), "static");
});

test("always-animating shader and audio without opt-in are rejected", () => {
  const a = defaultSpatialLayer();
  a.shader.sleepAfterSeconds = 0;
  assert.ok(validateSpatial(a).length > 0);
  const b = defaultSpatialLayer();
  b.shader.fpsCap = 240;
  assert.ok(validateSpatial(b).length > 0);
  const c = defaultSpatialLayer();
  c.shader.reaction = "audio";
  assert.ok(validateSpatial(c).length > 0);
  c.shader.audioOptIn = true;
  assert.deepEqual(validateSpatial(c), []);
});

test("command-line apps and unknown pin spaces are rejected", () => {
  const a = defaultSpatialLayer();
  a.spaces[0].apps = ["rm -rf /"];
  assert.ok(validateSpatial(a).length > 0);
  const b = defaultSpatialLayer();
  b.pins[0].spaceId = "nope";
  assert.ok(validateSpatial(b).length > 0);
});

test("export is deterministic and honest", () => {
  const layer = defaultSpatialLayer();
  const a = planSpatialExport(layer);
  const b = planSpatialExport(layer);
  assert.deepEqual(a, b);
  assert.equal(a.files.length, 4);
  assert.ok(a.warnings.some((w) => w.includes("not live windows")));
});

test("reduced motion cuts overview animation", () => {
  const { overview } = defaultSpatialLayer();
  assert.equal(effectiveAnimationMs(overview, false), 220);
  assert.equal(effectiveAnimationMs(overview, true), 0);
});
