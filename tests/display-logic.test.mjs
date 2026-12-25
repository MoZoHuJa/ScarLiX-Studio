import { test } from "node:test";
import assert from "node:assert/strict";
import {
  logicalSize,
  collisions,
  snapPosition,
  fitTransform,
} from "../src/lib/displayLogic.js";

const dp = {
  name: "DP-1",
  enabled: true,
  mode: { width: 2560, height: 1600, refreshMhz: 119963 },
  scaleMilli: 1250,
  transform: "rotate-90",
  x: 0,
  y: 0,
  vrr: "off",
};
const edp = {
  name: "eDP-1",
  enabled: true,
  mode: { width: 2880, height: 1800, refreshMhz: 120000 },
  scaleMilli: 1500,
  transform: "normal",
  x: 1280,
  y: 848,
  vrr: "on-demand",
};

test("logical size mirrors the Rust core", () => {
  assert.deepEqual(logicalSize(dp), { width: 1280, height: 2048 });
  assert.deepEqual(logicalSize(edp), { width: 1920, height: 1200 });
});

test("touching edges do not collide, overlap does", () => {
  assert.deepEqual(collisions([dp, edp]), []);
  assert.deepEqual(collisions([dp, { ...edp, x: 100, y: 100 }]), [
    ["DP-1", "eDP-1"],
  ]);
  assert.deepEqual(
    collisions([dp, { ...edp, x: 100, y: 100, enabled: false }]),
    [],
  );
});

test("snapping flush and aligned, far stays", () => {
  assert.deepEqual(snapPosition(edp, 1295, 860, [dp], 24), {
    x: 1280,
    y: 848,
  });
  assert.deepEqual(snapPosition(edp, 3000, 3000, [dp], 24), {
    x: 3000,
    y: 3000,
  });
});

test("fit transform keeps everything inside the box", () => {
  const t = fitTransform([dp, edp], 800, 520);
  assert.ok(t.scale > 0);
  const right = 3200 * t.scale + t.offsetX;
  assert.ok(right <= 800, `right edge ${right} inside canvas`);
});
