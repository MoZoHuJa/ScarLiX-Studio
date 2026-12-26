import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

// GUI fixes observed on hugox via TailRemote (2026-12-26): content
// cut off without a visible scrollbar, dead space in the
// Environment card, and small low-contrast secondary text.
const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");
const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");

test("main content scrolls inside the shell with a visible scrollbar", () => {
  assert.match(css, /\.shell \{[^}]*height: 100dvh/);
  assert.match(css, /\.layout \{[^}]*overflow-y: auto/);
  assert.match(css, /\.layout \{[^}]*min-height: 0/);
  assert.match(css, /scrollbar-gutter: stable/);
  assert.match(css, /\.layout::-webkit-scrollbar \{ width: 12px; \}/);
});

test("environment card uses a responsive grid, not one narrow column", () => {
  assert.match(app, /<dl class="env-grid">/);
  assert.match(css, /\.env-grid \{[^}]*auto-fit/);
  assert.ok((app.match(/class="env-item"/g) ?? []).length >= 6);
});

test("secondary text is large and lifted toward the main text colour", () => {
  assert.match(css, /--studio-text-secondary: color-mix/);
  assert.match(css, /font-size: 17px/);
  assert.match(css, /\.subtitle \{[^}]*font-size: 1rem/);
  assert.match(css, /label \{[^}]*font-size: 1rem/);
});

test("no UI font-size below 0.9rem in styles or components", () => {
  const libDir = new URL("../src/lib/", import.meta.url);
  const files = readdirSync(libDir)
    .filter((f) => f.endsWith(".svelte"))
    .map((f) => readFileSync(new URL(f, libDir), "utf8"));
  for (const source of [css, ...files]) {
    for (const match of source.matchAll(/font-size: (0\.\d+)rem/g)) {
      assert.ok(
        Number(match[1]) >= 0.9,
        `font-size ${match[1]}rem is below the readable minimum`,
      );
    }
  }
});
