import { test } from "node:test";
import assert from "node:assert/strict";
import {
  bentoPack,
  clampRectToPlate,
  createHistory,
  defaultCanvasElements,
  fitView,
  screenToWorld,
  semanticZoom,
  snapRect,
  snapValue,
  worldToScreen,
  zoomAt,
} from "../src/lib/canvasLogic.js";

test("semanticZoom bands and boundaries", () => {
  assert.equal(semanticZoom(0.1), "overview");
  assert.equal(semanticZoom(0.54), "overview");
  assert.equal(semanticZoom(0.55), "normal");
  assert.equal(semanticZoom(1), "normal");
  assert.equal(semanticZoom(1.6), "normal");
  assert.equal(semanticZoom(1.61), "detail");
  assert.equal(semanticZoom(4), "detail");
  assert.equal(semanticZoom(NaN), "normal");
});

test("zoomAt zooms towards the cursor and clamps scale", () => {
  const view = { scale: 1, tx: 0, ty: 0 };
  const cursor = { x: 400, y: 300 };
  const zoomed = zoomAt(view, cursor, 2);
  assert.deepEqual(zoomed, { scale: 2, tx: -400, ty: -300 });
  // The world point under the cursor stays under the cursor.
  assert.deepEqual(screenToWorld(zoomed, cursor), screenToWorld(view, cursor));
  assert.deepEqual(view, { scale: 1, tx: 0, ty: 0 }); // input untouched

  assert.equal(zoomAt(view, cursor, 100).scale, 4);
  assert.equal(zoomAt(view, cursor, 0.001).scale, 0.1);
  // Even clamped, the cursor anchor holds.
  const clamped = zoomAt({ scale: 3, tx: 10, ty: 20 }, cursor, 100);
  const before = screenToWorld({ scale: 3, tx: 10, ty: 20 }, cursor);
  const after = screenToWorld(clamped, cursor);
  assert.ok(Math.abs(before.x - after.x) < 1e-9);
  assert.ok(Math.abs(before.y - after.y) < 1e-9);

  // Invalid factors leave the view alone.
  assert.deepEqual(zoomAt(view, cursor, 0), view);
  assert.deepEqual(zoomAt(view, cursor, NaN), view);
});

test("fitView centres the plate, padding included", () => {
  assert.deepEqual(fitView(1600, 900, 800, 450), { scale: 0.5, tx: 0, ty: 0 });
  assert.deepEqual(fitView(1600, 900, 1000, 900), { scale: 0.625, tx: 0, ty: 168.75 });
  const padded = fitView(1600, 900, 840, 490, 20);
  assert.equal(padded.scale, 0.5);
  assert.deepEqual([padded.tx, padded.ty], [20, 20]);
  assert.deepEqual(fitView(0, 900, 800, 450), { scale: 1, tx: 0, ty: 0 });
  assert.deepEqual(fitView(1600, 900, -1, 450), { scale: 1, tx: 0, ty: 0 });
});

test("screenToWorld and worldToScreen are inverses", () => {
  const view = { scale: 2.5, tx: -120, ty: 40 };
  const world = { x: 333, y: 222 };
  const screen = worldToScreen(view, world);
  assert.deepEqual(screen, { x: 712.5, y: 595 });
  assert.deepEqual(screenToWorld(view, screen), world);
  // A degenerate scale never divides by zero.
  assert.deepEqual(screenToWorld({ scale: 0, tx: 5, ty: 6 }, { x: 15, y: 26 }), {
    x: 10,
    y: 20,
  });
});

test("snapValue prefers the nearest guide, grid on ties loses", () => {
  assert.deepEqual(snapValue(103, 20, [104], 8), { value: 104, guide: 104 });
  assert.deepEqual(snapValue(103, 20, [], 8), { value: 100, guide: null });
  // Grid multiple 100 and guide 106 are both 3 away: guide wins.
  assert.deepEqual(snapValue(103, 20, [106], 8), { value: 106, guide: 106 });
  // Threshold is inclusive, beyond it nothing snaps.
  assert.deepEqual(snapValue(108, null, [100], 8), { value: 100, guide: 100 });
  assert.deepEqual(snapValue(109, null, [100], 8), { value: 109, guide: null });
  assert.deepEqual(snapValue(103, 0, null, 8), { value: 103, guide: null });
  assert.deepEqual(snapValue(103, null, [NaN, "x"], 8), { value: 103, guide: null });
});

test("snapRect aligns edges and centres, reports guide lines", () => {
  const other = { id: "a", x: 200, y: 100, width: 100, height: 80 };
  // Right edge 202 snaps to the other's left edge 200.
  const edge = snapRect(
    { id: "b", x: 102, y: 400, width: 100, height: 50, label: "keep" },
    [other],
    null,
    8,
  );
  assert.equal(edge.rect.x, 100);
  assert.equal(edge.rect.y, 400);
  assert.equal(edge.rect.label, "keep");
  assert.deepEqual(edge.guides, { x: [200], y: [] });

  // Same size, near-aligned: left, centre and right all align.
  const centred = snapRect(
    { id: "b", x: 147, y: 103, width: 100, height: 80 },
    [{ id: "a", x: 150, y: 100, width: 100, height: 80 }],
    null,
    8,
  );
  assert.deepEqual([centred.rect.x, centred.rect.y], [150, 100]);
  assert.deepEqual(centred.guides.x, [150, 200, 250]);
  assert.deepEqual(centred.guides.y, [100, 140, 180]);

  // Beyond the threshold the rect stays put and no guides show.
  const far = snapRect({ x: 120, y: 400, width: 50, height: 50 }, [other], null, 8);
  assert.deepEqual([far.rect.x, far.rect.y], [120, 400]);
  assert.deepEqual(far.guides, { x: [], y: [] });
});

test("snapRect snaps to the grid and never to itself", () => {
  const grid = snapRect({ x: 103, y: 47, width: 50, height: 50 }, [], 20, 8);
  assert.deepEqual([grid.rect.x, grid.rect.y], [100, 50]);
  assert.deepEqual(grid.guides, { x: [], y: [] });

  const self = { id: "same", x: 103, y: 47, width: 50, height: 50 };
  const result = snapRect(self, [self], null, 8);
  assert.deepEqual([result.rect.x, result.rect.y], [103, 47]);
  assert.deepEqual(self, { id: "same", x: 103, y: 47, width: 50, height: 50 });
});

test("clampRectToPlate keeps the rect inside, size unchanged", () => {
  assert.deepEqual(
    clampRectToPlate({ x: -20, y: 950, width: 200, height: 100, id: "w" }, 1600, 900),
    { x: 0, y: 800, width: 200, height: 100, id: "w" },
  );
  assert.deepEqual(clampRectToPlate({ x: 100, y: 100, width: 50, height: 50 }, 1600, 900), {
    x: 100,
    y: 100,
    width: 50,
    height: 50,
  });
  // Larger than the plate: pinned to the origin, not shrunk.
  assert.deepEqual(clampRectToPlate({ x: 30, y: 30, width: 2000, height: 1000 }, 1600, 900), {
    x: 0,
    y: 0,
    width: 2000,
    height: 1000,
  });
});

test("bentoPack packs rows in input order and preserves fields", () => {
  const elements = [
    { id: "a", x: 9, y: 9, width: 100, height: 50, locked: false },
    { id: "b", x: 9, y: 9, width: 100, height: 80, locked: true },
    { id: "c", x: 9, y: 9, width: 100, height: 50, locked: false },
  ];
  const packed = bentoPack(elements, 250, 500, 10);
  assert.deepEqual(
    packed.map(({ id, x, y }) => [id, x, y]),
    [
      ["a", 0, 0],
      ["b", 110, 0],
      ["c", 0, 90], // wrapped below the tallest row element + gap
    ],
  );
  assert.equal(packed[1].locked, true);
  assert.equal(elements[0].x, 9); // inputs untouched
  assert.deepEqual(bentoPack([], 250, 500, 10), []);
});

test("bentoPack scales down uniformly when it overflows", () => {
  const elements = [
    { id: "a", width: 100, height: 50 },
    { id: "b", width: 100, height: 80 },
    { id: "c", width: 100, height: 50 },
  ];
  // Packed height would be 140 on a 70 tall plate: factor 0.5.
  const packed = bentoPack(elements, 250, 70, 10);
  assert.deepEqual(
    packed.map(({ x, y, width, height }) => [x, y, width, height]),
    [
      [0, 0, 50, 25],
      [55, 0, 50, 40],
      [0, 45, 50, 25],
    ],
  );
  assert.equal(packed[2].y + packed[2].height, 70);

  // A single element wider than the plate scales to fit the width.
  assert.deepEqual(bentoPack([{ id: "wide", width: 400, height: 100 }], 200, 200, 0), [
    { id: "wide", x: 0, y: 0, width: 200, height: 50 },
  ]);
});

test("createHistory undo/redo round trip and branch clearing", () => {
  const history = createHistory(10);
  assert.equal(history.canUndo(), false);
  assert.equal(history.canRedo(), false);
  assert.equal(history.undo({ v: 0 }), null);
  assert.equal(history.redo({ v: 0 }), null);

  history.push({ v: 1 });
  history.push({ v: 2 });
  assert.equal(history.canUndo(), true);
  assert.deepEqual(history.undo({ v: 3 }), { v: 2 });
  assert.equal(history.canRedo(), true);
  assert.deepEqual(history.undo({ v: 2 }), { v: 1 });
  assert.deepEqual(history.redo({ v: 1 }), { v: 2 });
  assert.deepEqual(history.redo({ v: 2 }), { v: 3 });
  assert.equal(history.canRedo(), false);

  // A fresh push after undo clears the redo branch.
  assert.deepEqual(history.undo({ v: 3 }), { v: 2 });
  history.push({ v: 99 });
  assert.equal(history.canRedo(), false);
  assert.equal(history.redo({ v: 99 }), null);
});

test("createHistory enforces the limit and deep-copies states", () => {
  const limited = createHistory(2);
  limited.push({ v: 1 });
  limited.push({ v: 2 });
  limited.push({ v: 3 });
  assert.deepEqual(limited.undo({ v: 4 }), { v: 3 });
  assert.deepEqual(limited.undo({ v: 3 }), { v: 2 });
  assert.equal(limited.undo({ v: 2 }), null); // v1 was dropped

  const disabled = createHistory(0);
  disabled.push({ v: 1 });
  assert.equal(disabled.canUndo(), false);

  const history = createHistory();
  const state = { items: [1, 2] };
  history.push(state);
  state.items.push(3); // mutating after push must not leak in
  const restored = history.undo({ items: [] });
  assert.deepEqual(restored, { items: [1, 2] });
  restored.items.push(9); // mutating the result must not leak back
  assert.deepEqual(history.redo(restored), { items: [] });
});

test("defaultCanvasElements is a simulated 1600x900 desktop", () => {
  const elements = defaultCanvasElements();
  const kinds = elements.map((el) => el.kind);
  assert.equal(kinds.filter((k) => k === "window").length, 2);
  for (const kind of ["bar", "widget", "island", "dock"]) {
    assert.ok(kinds.includes(kind), `missing ${kind}`);
  }
  const ids = new Set();
  for (const el of elements) {
    assert.deepEqual(Object.keys(el).sort(), [
      "height",
      "id",
      "kind",
      "label",
      "locked",
      "width",
      "x",
      "y",
      "z",
    ]);
    assert.ok(!ids.has(el.id), `duplicate id ${el.id}`);
    ids.add(el.id);
    assert.ok(el.x >= 0 && el.y >= 0);
    assert.ok(el.x + el.width <= 1600 && el.y + el.height <= 900);
    assert.equal(typeof el.locked, "boolean");
  }
  const bar = elements.find((el) => el.kind === "bar");
  assert.deepEqual([bar.x, bar.y, bar.width], [0, 0, 1600]);
  const clock = elements.find((el) => el.id === "clock");
  assert.equal(clock.label, "Clock");

  // Fresh objects per call: mutating one set leaves the next clean.
  elements[0].x = 999;
  assert.equal(defaultCanvasElements()[0].x, 0);
});
