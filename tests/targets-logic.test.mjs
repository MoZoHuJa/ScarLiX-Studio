import { test } from "node:test";
import assert from "node:assert/strict";
import {
  capabilityColumns,
  cellFor,
  degradationSummary,
  supportCounts,
  zoomCapableTargets,
} from "../src/lib/targetsLogic.js";

const matrix = [
  {
    id: "niri",
    cells: [
      { capability: "theme.colors", support: "partial", degradation: "ring only" },
      { capability: "canvas.zoom", support: "unsupported", degradation: "no zoom" },
      { capability: "keybinds", support: "supported", degradation: "" },
    ],
  },
  {
    id: "driftwm",
    cells: [
      { capability: "theme.colors", support: "partial", degradation: "verified keys" },
      { capability: "canvas.zoom", support: "supported", degradation: "" },
      { capability: "glass.blur", support: "unknown", degradation: "unverified" },
    ],
  },
];

test("columns keep backend order without duplicates", () => {
  assert.deepEqual(capabilityColumns(matrix), [
    "theme.colors",
    "canvas.zoom",
    "keybinds",
    "glass.blur",
  ]);
  assert.deepEqual(capabilityColumns(null), []);
});

test("missing cell reads as unknown, never supported", () => {
  assert.equal(cellFor(matrix[0], "glass.blur").support, "unknown");
  assert.equal(cellFor(null, "canvas.zoom").support, "unknown");
});

test("support counts tally every level", () => {
  assert.deepEqual(supportCounts(matrix[0]), {
    supported: 1,
    partial: 1,
    unsupported: 1,
    unknown: 0,
  });
  assert.deepEqual(supportCounts(null), {
    supported: 0,
    partial: 0,
    unsupported: 0,
    unknown: 0,
  });
});

test("degradation summary drops supported and sorts worst first", () => {
  const summary = degradationSummary([
    { capability: "a", support: "partial", message: "p" },
    { capability: "b", support: "supported", message: "" },
    { capability: "c", support: "unsupported", message: "u" },
    { capability: "d", support: "unknown", message: "?" },
  ]);
  assert.deepEqual(
    summary.map((d) => d.capability),
    ["c", "d", "a"],
  );
});

test("only canvas compositors claim real zoom", () => {
  assert.deepEqual(zoomCapableTargets(matrix), ["driftwm"]);
});
