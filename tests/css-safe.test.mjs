import { test } from "node:test";
import assert from "node:assert/strict";
import { safeColor, safeNumber, safeFontFamily } from "../src/lib/cssSafe.js";

test("safeColor accepts hex and refuses CSS injection", () => {
  assert.equal(safeColor("#a1b2c3"), "#a1b2c3");
  assert.equal(safeColor("#a1b2c3d4"), "#a1b2c3d4");
  assert.equal(safeColor("#ab;cd}"), "#888888");
  assert.equal(safeColor("red; background:url(x)"), "#888888");
  assert.equal(safeColor(undefined, "#111111"), "#111111");
});

test("safeNumber clamps and refuses non-finite", () => {
  assert.equal(safeNumber(5, 0, 10, 1), 5);
  assert.equal(safeNumber(99, 0, 10, 1), 10);
  assert.equal(safeNumber(Number.NaN, 0, 10, 1), 1);
  assert.equal(safeNumber(Infinity, 0, 10, 1), 1);
});

test("safeFontFamily refuses metacharacters and newlines", () => {
  assert.equal(safeFontFamily("Inter"), "Inter");
  assert.equal(safeFontFamily("Font; } body {"), "sans-serif");
  assert.equal(safeFontFamily("a\nb"), "sans-serif");
});
