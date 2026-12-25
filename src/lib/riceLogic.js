/**
 * Pure UI logic for the rice compositor chapter (Milestone P),
 * mirroring the Rust core chord rules so conflicts show instantly
 * in the editor. The core re-validates everything on validate,
 * plan and apply; this only drives highlighting.
 */

const MODIFIERS = ["Mod", "Super", "Ctrl", "Alt", "Shift"];

/** Canonical chord form, or null when malformed (core rules). */
export function normalizeChord(chord) {
  const text = String(chord ?? "").trim();
  if (!text || /\s/.test(text)) return null;
  const parts = text.split("+");
  if (parts.some((p) => !p) || parts.length > MODIFIERS.length + 1) return null;
  const key = parts[parts.length - 1];
  if (!/^[A-Za-z0-9_]+$/.test(key)) return null;
  if (MODIFIERS.some((m) => m.toLowerCase() === key.toLowerCase())) return null;
  const canonical = [];
  for (const part of parts.slice(0, -1)) {
    const found = MODIFIERS.find((m) => m.toLowerCase() === part.toLowerCase());
    if (!found || canonical.includes(found)) return null;
    canonical.push(found);
  }
  canonical.sort((a, b) => MODIFIERS.indexOf(a) - MODIFIERS.indexOf(b));
  return [...canonical, key].join("+");
}

/** Map of normalized chord -> bind ids, only for enabled conflicts. */
export function keybindConflicts(binds) {
  const groups = new Map();
  for (const bind of binds ?? []) {
    if (!bind.enabled) continue;
    const chord = normalizeChord(bind.chord);
    if (!chord) continue;
    const ids = groups.get(chord) ?? [];
    ids.push(bind.id);
    groups.set(chord, ids);
  }
  for (const [chord, ids] of groups) {
    if (ids.length < 2) groups.delete(chord);
  }
  return groups;
}

/** Ids of binds that take part in a conflict (for row highlight). */
export function conflictingBindIds(binds) {
  const ids = new Set();
  for (const group of keybindConflicts(binds).values()) {
    for (const id of group) ids.add(id);
  }
  return ids;
}
