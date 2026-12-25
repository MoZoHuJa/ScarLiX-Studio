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
