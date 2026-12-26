import { test } from "node:test";
import assert from "node:assert/strict";
import {
  conflictingBindIds,
  keybindConflicts,
  normalizeChord,
} from "../src/lib/riceLogic.js";

test("normalizeChord mirrors core rules", () => {
  assert.equal(normalizeChord("Shift+Mod+Q"), "Mod+Shift+Q");
  assert.equal(normalizeChord("ctrl+alt+Delete"), "Ctrl+Alt+Delete");
  assert.equal(normalizeChord("Print"), "Print");
  assert.equal(normalizeChord("Mod+Mod+Q"), null);
  assert.equal(normalizeChord("Mod+Shift"), null);
  assert.equal(normalizeChord("Mod+Q;rm"), null);
  assert.equal(normalizeChord("Hyper+Q"), null);
  assert.equal(normalizeChord(""), null);
});

test("keybindConflicts finds enabled duplicates only", () => {
  const binds = [
    { id: "a", chord: "Mod+Q", enabled: true },
    { id: "b", chord: "mod+Q", enabled: true },
    { id: "c", chord: "Mod+Q", enabled: false },
    { id: "d", chord: "Mod+W", enabled: true },
  ];
  const conflicts = keybindConflicts(binds);
  assert.deepEqual([...conflicts.keys()], ["Mod+Q"]);
  assert.deepEqual([...conflictingBindIds(binds)].sort(), ["a", "b"]);
});

test("live preview values mirror core parsers (point 12)", async () => {
  const { cpuPercent, memUsedPercent, primaryInterface, weatherConfig, liveChipText } =
    await import("../src/lib/riceLogic.js");
  assert.equal(cpuPercent({ total: 1000, idle: 800 }, { total: 2000, idle: 1600 }), 20);
  assert.equal(cpuPercent(null, { total: 1, idle: 0 }), null);
  assert.equal(cpuPercent({ total: 5, idle: 5 }, { total: 5, idle: 5 }), null);
  assert.equal(memUsedPercent({ totalKb: 16000, availableKb: 4000 }), 75);
  assert.equal(memUsedPercent(null), null);
  const ifaces = [
    { name: "lo", up: true, wireless: false },
    { name: "wlan0", up: false, wireless: true },
    { name: "enp46s0", up: true, wireless: false },
  ];
  assert.equal(primaryInterface(ifaces).name, "enp46s0");
  assert.equal(primaryInterface(ifaces.slice(0, 2)), null);

  // Weather is opt-in: no source or bad coordinates => no config.
  assert.equal(weatherConfig(undefined), null);
  assert.equal(weatherConfig({ latitude: 48.1, longitude: 17.1 }), null);
  assert.equal(
    weatherConfig({ weatherSource: "open-meteo", latitude: 999, longitude: 17.1 }),
    null,
  );
  assert.deepEqual(
    weatherConfig({
      weatherSource: "open-meteo",
      latitude: 48.1486,
      longitude: 17.1077,
      locationName: " Bratislava ",
    }),
    { latitude: 48.1486, longitude: 17.1077, locationName: "Bratislava" },
  );

  const live = {
    cpu: { total: 2000, idle: 1600 },
    mem: { totalKb: 16000, availableKb: 4000 },
    battery: { percent: 85, state: "charging" },
    interfaces: ifaces,
  };
  const prev = { total: 1000, idle: 800 };
  const now = new Date(2026, 11, 26, 21, 5);
  assert.equal(liveChipText("clock", live, prev, now, null), "21:05");
  assert.equal(liveChipText("battery", live, prev, now, null), "85%+");
  assert.equal(liveChipText("network", live, prev, now, null), "enp46s0");
  assert.equal(liveChipText("cpu", live, prev, now, null), "20%");
  assert.equal(liveChipText("ram", live, prev, now, null), "75%");
  assert.equal(liveChipText("weather", live, prev, now, null), null);
  assert.equal(
    liveChipText("weather", live, prev, now, { temperatureC: 3.4, weatherCode: 61 }),
    "3°C",
  );
  // No battery on a desktop: label fallback, never a fake value.
  assert.equal(
    liveChipText("battery", { ...live, battery: null }, prev, now, null),
    null,
  );
  assert.equal(liveChipText("brightness", live, prev, now, null), null);
});
