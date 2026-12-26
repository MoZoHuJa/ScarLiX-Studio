import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

// GUI fixes observed on hugox via TailRemote (2026-12-26): content
// cut off without a visible scrollbar, dead space in the
// Environment card, and small low-contrast secondary text.
const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");
const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");

test("main content scrolls inside the shell with a visible scrollbar", () => {
  assert.match(css, /\.shell \{[^}]*height: 100vh; height: 100dvh/);
  assert.match(css, /\.layout \{[^}]*overflow-y: auto/);
  assert.match(css, /\.layout \{[^}]*min-height: 0/);
  // Second hugox report (2026-12-26): the styled native scrollbar
  // was still invisible in WebKitGTK, which ignores
  // ::-webkit-scrollbar and auto-hides its thin GTK overlay
  // scrollbar. The native one is hidden and App.svelte draws an
  // always-visible custom rail instead.
  assert.match(css, /\.layout \{[^}]*scrollbar-width: none/);
  assert.match(css, /\.scroll-rail \{[^}]*position: absolute/);
  assert.match(css, /\.scroll-thumb \{[^}]*background: var\(--studio-primary\)/);
  assert.match(app, /class="scroll-rail"/);
  assert.match(app, /class="scroll-thumb"/);
  assert.match(app, /onscroll=\{updateScrollThumb\}/);
  assert.match(app, /new ResizeObserver\(updateScrollThumb\)/);
  // Bottom padding on .content, not the scroll container (WebKit
  // drops scroll-container bottom padding on overflow).
  assert.match(css, /\.content \{[^}]*padding-bottom:/);
});

test("environment card uses an even grid, not a ragged auto-fit row", () => {
  assert.match(app, /<dl class="env-grid">/);
  // Six facts in deterministic 3+3 rows; auto-fit left 4+2.
  assert.match(
    css,
    /\.env-grid \{\s*grid-template-columns: repeat\(3, minmax\(0, 1fr\)\)/,
  );
  assert.doesNotMatch(css, /\.env-grid \{[^}]*auto-fit/);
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

test("long lines wrap inside cards instead of being cut off", () => {
  // Third hugox report (2026-12-26, maximized window): long lines
  // in Shell/Rice and Modes cards overflowed and were cut mid-word
  // at the card edge, with dead strips beside the layout. Grid
  // tracks must be shrinkable and long tokens must wrap.
  assert.match(css, /width: min\(96rem, 100%\)/);
  assert.match(css, /\.content > \*, section > \* \{ min-width: 0/);
  assert.match(css, /code \{ overflow-wrap: anywhere/);
  assert.match(css, /pre \{ max-width: 100%; overflow-wrap: anywhere/);
  assert.match(css, /input, textarea, select \{ min-width: 0; max-width: 100%/);
  // No bare 1fr grid track anywhere: its automatic minimum is the
  // content size, which is what stretched the cards.
  const libDir = new URL("../src/lib/", import.meta.url);
  const sources = [css, ...readdirSync(libDir)
    .filter((f) => f.endsWith(".svelte"))
    .map((f) => readFileSync(new URL(f, libDir), "utf8"))];
  for (const source of sources) {
    for (const match of source.matchAll(/grid-template-columns: ([^;]+);/g)) {
      assert.doesNotMatch(match[1], /(^|[\s(])1fr(\s|$)/,
        `bare 1fr track can overflow: ${match[1]}`);
      assert.doesNotMatch(match[1], /minmax\(\d+(\.\d+)?(rem|px), 1fr\)/,
        `uncapped minmax floor can overflow: ${match[1]}`);
    }
  }
});
