import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  isSafeRelativePath,
  validateManifest,
  validateTokens,
  validateProjectDir,
} from "../scripts/validate-sudp.mjs";

const validManifest = () => ({
  format: "SUDP",
  formatVersion: "1.0.0",
  project: {
    id: "org.example.midnight-theme",
    name: "Midnight",
    version: "1.0.0",
    type: "theme",
  },
  targets: [{ adapterId: "scarlix.noctalia", required: true }],
  content: { theme: "theme/tokens.json" },
  assets: [],
  extensions: {},
});

const validTokens = () => ({
  schemaVersion: "1.0.0",
  colors: Object.fromEntries(
    ["background", "surface", "surfaceElevated", "primary", "secondary",
     "accent", "text", "textMuted", "border", "success", "warning", "danger"]
      .map((k) => [k, "#10131C"]),
  ),
  effects: { panelOpacity: 0.94, blurIntent: 18 },
});

test("valid manifest and tokens pass", () => {
  assert.deepEqual(validateManifest(validManifest()), []);
  assert.deepEqual(validateTokens(validTokens()), []);
});

test("sample project on disk is valid", () => {
  assert.deepEqual(validateProjectDir("examples/themes/midnight"), []);
});

test("unsupported SUDP major version is rejected", () => {
  const m = validManifest();
  m.formatVersion = "2.0.0";
  assert.match(validateManifest(m).join("\n"), /unsupported SUDP version/);
});

test("path traversal and absolute paths are rejected", () => {
  assert.equal(isSafeRelativePath("../escape.json"), false);
  assert.equal(isSafeRelativePath("/etc/passwd"), false);
  assert.equal(isSafeRelativePath("theme/tokens.json"), true);
  const m = validManifest();
  m.assets = ["../../secret"];
  assert.match(validateManifest(m).join("\n"), /without traversal/);
});

test("secrets in a project file are rejected", () => {
  const m = validManifest();
  m.extensions = { provider: { apiKey: "sk-example" } };
  assert.match(validateManifest(m).join("\n"), /secrets must never/);
});

test("invalid project id and type are rejected", () => {
  const m = validManifest();
  m.project.id = "Midnight Theme!";
  m.project.type = "wallpaper";
  const errors = validateManifest(m).join("\n");
  assert.match(errors, /project\.id/);
  assert.match(errors, /project\.type/);
});

test("missing/invalid/unknown color tokens are rejected", () => {
  const t = validTokens();
  delete t.colors.accent;
  t.colors.primary = "purple";
  t.colors.noctaliaPanelColor = "#000000";
  const errors = validateTokens(t).join("\n");
  assert.match(errors, /colors\.accent: required/);
  assert.match(errors, /colors\.primary: invalid hex/);
  assert.match(errors, /unknown color token/);
});

test("out-of-range numeric tokens are rejected", () => {
  const t = validTokens();
  t.effects.panelOpacity = 1.5;
  t.typography = { sizeBase: 4, weightBold: 1200 };
  const errors = validateTokens(t).join("\n");
  assert.match(errors, /panelOpacity/);
  assert.match(errors, /sizeBase/);
  assert.match(errors, /weightBold/);
});

test("missing referenced theme file is reported", () => {
  const dir = mkdtempSync(join(tmpdir(), "sudp-test-"));
  mkdirSync(join(dir, "theme"));
  writeFileSync(join(dir, "project.sudp.json"), JSON.stringify(validManifest()));
  assert.match(validateProjectDir(dir).join("\n"), /referenced file not found/);
});
