import { test } from "node:test";
import assert from "node:assert/strict";
import { filterPresetCards, suggestPresetId } from "../src/lib/presetLogic.js";

const cards = [
  {
    meta: { name: "Cozy Violet", id: "org.example.cozy", author: "Anna", license: "MIT", isDark: true },
    hueFamily: "violet",
    barPosition: "top",
    barForm: "floating",
    valid: true,
  },
  {
    meta: { name: "Paper Light", id: "org.example.paper", author: "Ben", license: "Apache-2.0", isDark: false },
    hueFamily: "neutral",
    barPosition: "bottom",
    barForm: "strip",
    valid: true,
  },
  {
    meta: { name: "Broken", id: "org.example.broken", author: "Eve", license: "", isDark: true },
    hueFamily: "red",
    barPosition: "top",
    barForm: "pills",
    valid: false,
  },
];

test("filterPresetCards by query, hue, darkness and validity", () => {
  assert.equal(filterPresetCards(cards, {}).length, 3);
  assert.equal(filterPresetCards(cards, { query: "anna" }).length, 1);
  assert.equal(filterPresetCards(cards, { hueFamily: "violet" })[0].meta.name, "Cozy Violet");
  assert.equal(filterPresetCards(cards, { darkOnly: false }).length, 1);
  assert.equal(filterPresetCards(cards, { darkOnly: true }).length, 2);
  assert.equal(filterPresetCards(cards, { validOnly: true }).length, 2);
  assert.equal(filterPresetCards(cards, { query: "floating" }).length, 1);
});

test("suggestPresetId slugs names", () => {
  assert.equal(suggestPresetId("My Cozy Rice!"), "org.example.my-cozy-rice");
  assert.equal(suggestPresetId(""), "org.example.my-rice");
});
