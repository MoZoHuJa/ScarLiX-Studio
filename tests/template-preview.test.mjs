import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const rice = readFileSync(new URL("../src/lib/RiceStudio.svelte", import.meta.url), "utf8");
const preset = readFileSync(new URL("../src/lib/PresetStudio.svelte", import.meta.url), "utf8");
const i18n = readFileSync(new URL("../src/lib/i18n.js", import.meta.url), "utf8");

test("three featured templates have plate previews and one-click creation", () => {
  assert.match(rice, /featuredTemplates/);
  assert.match(rice, /class="template-plate"/);
  assert.match(rice, /template\.seedColors/);
  assert.match(rice, /onclick=\{\(\) => createDraft\(template\)\}/);
  assert.match(rice, /rice\.useTemplate/);
  for (const id of ["scarlix-dev", "scarlix-gaming", "scarlix-family-focus"]) {
    assert.equal(i18n.split(`rice.template.${id}.description`).length - 1, 2, id);
  }
});

test("built-in presets preview bar, palette and highlights", () => {
  assert.match(preset, /preset\.barPosition/);
  assert.match(preset, /preset\.seedColors/);
  assert.match(preset, /preset\.highlights\.join/);
  assert.match(preset, /onMount\(\(\) => \{/);
});
