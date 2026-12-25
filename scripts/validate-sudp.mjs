#!/usr/bin/env node
// Zero-dependency SUDP fixture validator (bootstrap/CI tooling).
//
// This mirrors schemas/sudp/project-1.0.0.json and
// schemas/theme/tokens-1.0.0.json so fixtures can be checked before the
// Rust core exists. The canonical validator will live in the Rust core
// (guide section 3.1); when it lands, this script must agree with it or
// be retired. It never writes files and never executes project content.

import { readFileSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const SEMVER = /^[0-9]+\.[0-9]+\.[0-9]+$/;
const SUDP_V1 = /^1\.[0-9]+\.[0-9]+$/;
const REVERSE_ID = /^[a-z0-9]+(\.[a-z0-9-]+)+$/;
const HEX_COLOR = /^#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$/;
const SECRET_KEY = /^(api[-_]?key|access[-_]?token|auth[-_]?token|password|secret|private[-_]?key)$/i;

export const REQUIRED_COLORS = [
  "background", "surface", "surfaceElevated", "primary", "secondary",
  "accent", "text", "textMuted", "border", "success", "warning", "danger",
];

export function isSafeRelativePath(p) {
  if (typeof p !== "string" || p.length === 0) return false;
  if (p.startsWith("/") || /^[a-zA-Z]:/.test(p)) return false;
  if (p.includes("\\")) return false;
  return !p.split("/").includes("..");
}

function scanSecrets(value, path, errors) {
  if (Array.isArray(value)) {
    value.forEach((v, i) => scanSecrets(v, `${path}[${i}]`, errors));
  } else if (value && typeof value === "object") {
    for (const [k, v] of Object.entries(value)) {
      if (SECRET_KEY.test(k)) {
        errors.push(`${path}.${k}: secrets must never be stored in a project file`);
      }
      scanSecrets(v, `${path}.${k}`, errors);
    }
  }
}

export function validateManifest(m) {
  const errors = [];
  if (!m || typeof m !== "object" || Array.isArray(m)) {
    return ["manifest: must be a JSON object"];
  }
  if (m.format !== "SUDP") errors.push('format: must be "SUDP"');
  if (!SUDP_V1.test(m.formatVersion ?? "")) {
    errors.push(`formatVersion: unsupported SUDP version ${JSON.stringify(m.formatVersion)} (major 1 required)`);
  }
  const p = m.project;
  if (!p || typeof p !== "object") {
    errors.push("project: required object missing");
  } else {
    if (!REVERSE_ID.test(p.id ?? "")) errors.push(`project.id: invalid reverse-domain id ${JSON.stringify(p.id)}`);
    if (!p.name) errors.push("project.name: required");
    if (!SEMVER.test(p.version ?? "")) errors.push(`project.version: invalid semver ${JSON.stringify(p.version)}`);
    if (!["theme", "widget", "plugin", "rice", "mixed"].includes(p.type)) {
      errors.push(`project.type: must be theme|widget|plugin|mixed, got ${JSON.stringify(p.type)}`);
    }
  }
  for (const [i, t] of (m.targets ?? []).entries()) {
    if (!REVERSE_ID.test(t?.adapterId ?? "")) {
      errors.push(`targets[${i}].adapterId: invalid id ${JSON.stringify(t?.adapterId)}`);
    }
  }
  const paths = [
    ...(m.content?.theme ? [["content.theme", m.content.theme]] : []),
    ...(m.content?.rice ? [["content.rice", m.content.rice]] : []),
    ...(m.content?.widgets ?? []).map((w, i) => [`content.widgets[${i}]`, w]),
    ...(m.content?.plugins ?? []).map((w, i) => [`content.plugins[${i}]`, w]),
    ...(m.assets ?? []).map((a, i) => [`assets[${i}]`, a]),
  ];
  for (const [label, pth] of paths) {
    if (!isSafeRelativePath(pth)) {
      errors.push(`${label}: must be a project-relative path without traversal, got ${JSON.stringify(pth)}`);
    }
  }
  scanSecrets(m, "manifest", errors);
  return errors;
}

function checkRange(errors, label, value, min, max) {
  if (value === undefined) return;
  if (typeof value !== "number" || Number.isNaN(value) || value < min || value > max) {
    errors.push(`${label}: must be a number in [${min}, ${max}], got ${JSON.stringify(value)}`);
  }
}

export function validateTokens(t) {
  const errors = [];
  if (!t || typeof t !== "object" || Array.isArray(t)) {
    return ["tokens: must be a JSON object"];
  }
  if (!SUDP_V1.test(t.schemaVersion ?? "")) {
    errors.push(`schemaVersion: unsupported token schema version ${JSON.stringify(t.schemaVersion)} (major 1 required)`);
  }
  const colors = t.colors ?? {};
  for (const name of REQUIRED_COLORS) {
    if (!(name in colors)) errors.push(`colors.${name}: required color token missing`);
    else if (!HEX_COLOR.test(colors[name])) {
      errors.push(`colors.${name}: invalid hex color ${JSON.stringify(colors[name])}`);
    }
  }
  for (const name of Object.keys(colors)) {
    if (!REQUIRED_COLORS.includes(name)) errors.push(`colors.${name}: unknown color token`);
  }
  checkRange(errors, "typography.sizeBase", t.typography?.sizeBase, 8, 32);
  for (const w of ["weightRegular", "weightMedium", "weightBold"]) {
    checkRange(errors, `typography.${w}`, t.typography?.[w], 100, 900);
  }
  checkRange(errors, "effects.panelOpacity", t.effects?.panelOpacity, 0, 1);
  for (const [group, keys] of [
    ["shape", ["radiusSmall", "radiusMedium", "radiusLarge", "borderWidth"]],
    ["spacing", ["xs", "sm", "md", "lg", "xl"]],
    ["effects", ["blurIntent"]],
  ]) {
    for (const k of keys) checkRange(errors, `${group}.${k}`, t[group]?.[k], 0, Number.MAX_VALUE);
  }
  scanSecrets(t, "tokens", errors);
  return errors;
}

export function validateProjectDir(dir) {
  const errors = [];
  const manifestPath = join(dir, "project.sudp.json");
  if (!existsSync(manifestPath)) return [`${manifestPath}: not found`];
  let manifest;
  try {
    manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
  } catch (e) {
    return [`project.sudp.json: invalid JSON (${e.message})`];
  }
  errors.push(...validateManifest(manifest));
  const themeRel = manifest.content?.theme;
  if (themeRel && isSafeRelativePath(themeRel)) {
    const themePath = join(dir, themeRel);
    if (!existsSync(themePath)) {
      errors.push(`content.theme: referenced file not found: ${themeRel}`);
    } else {
      try {
        errors.push(...validateTokens(JSON.parse(readFileSync(themePath, "utf8"))));
      } catch (e) {
        errors.push(`${themeRel}: invalid JSON (${e.message})`);
      }
    }
  }
  return errors;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const dir = process.argv[2];
  if (!dir) {
    console.error("usage: validate-sudp.mjs <project-dir>");
    process.exit(2);
  }
  const errors = validateProjectDir(dir);
  if (errors.length > 0) {
    console.error(`INVALID ${dir}`);
    for (const e of errors) console.error(`  - ${e}`);
    process.exit(1);
  }
  console.log(`OK ${dir}: SUDP project is valid`);
}
