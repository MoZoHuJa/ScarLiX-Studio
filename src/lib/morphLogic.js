/**
 * Pure morph logic for Milestone U: morphing surfaces (island,
 * bar cards, bento hub), synchronized widgets, Scenes and the
 * glass toggle with exact restore. Mirrors
 * crates/scarlix-core/src/morph.rs; the core validates on save.
 */

export const SURFACE_KINDS = ["island", "bar-card", "bento-hub"];
export const MORPH_TRIGGERS = ["hover", "click", "hotkey", "notification"];

export function surfaceTemplates() {
  return [
    {
      id: "island",
      kind: "island",
      label: "Island",
      collapsed: { width: 180, height: 36, radius: 18 },
      expanded: { width: 420, height: 160, radius: 28 },
      trigger: "notification",
      widgets: [{ widget: "media", syncGroup: "media" }],
    },
    {
      id: "bar-cards",
      kind: "bar-card",
      label: "Bar cards",
      collapsed: { width: 640, height: 40, radius: 20 },
      expanded: { width: 640, height: 320, radius: 24 },
      trigger: "hover",
      widgets: [{ widget: "clock" }, { widget: "weather" }],
    },
    {
      id: "bento-hub",
      kind: "bento-hub",
      label: "Bento hub",
      collapsed: { width: 48, height: 48, radius: 24 },
      expanded: { width: 1200, height: 760, radius: 32 },
      trigger: "hotkey",
      widgets: [
        { widget: "media", syncGroup: "media" },
        { widget: "calendar" },
        { widget: "sysmon" },
      ],
    },
  ];
}

/** Interpolate a morph state; t is clamped so previews never go negative. */
export function interpolateState(from, to, t) {
  const clamped = Number.isFinite(t) ? Math.min(1, Math.max(0, t)) : 0;
  const mix = (a, b) => a + (b - a) * clamped;
  return {
    width: mix(from.width, to.width),
    height: mix(from.height, to.height),
    radius: mix(from.radius, to.radius),
  };
}

/** Spring-ish easing for the morph preview (overshoot-free). */
export function morphEasing(t) {
  const clamped = Math.min(1, Math.max(0, t));
  return 1 - Math.pow(1 - clamped, 3);
}

/**
 * Synchronized widget groups: Map group -> [{surface, widget}].
 * A group showing two different widgets is a validation error in
 * the core; here it is reported so the editor can flag it.
 */
export function synchronizedWidgets(surfaces) {
  const groups = new Map();
  for (const surface of surfaces ?? []) {
    for (const slot of surface.widgets ?? []) {
      if (!slot.syncGroup) continue;
      if (!groups.has(slot.syncGroup)) groups.set(slot.syncGroup, []);
      groups.get(slot.syncGroup).push({ surface: surface.id, widget: slot.widget });
    }
  }
  return groups;
}

export function syncConflicts(surfaces) {
  const conflicts = [];
  for (const [group, placements] of synchronizedWidgets(surfaces)) {
    const widgets = new Set(placements.map((p) => p.widget));
    if (widgets.size > 1) conflicts.push(group);
  }
  return conflicts;
}

/**
 * Glass toggle with exact restore, mirroring the core: turning
 * glass off saves the current material and returns an opaque one;
 * turning it back on returns the saved material unchanged.
 * State shape: { glassSaved: material|null }.
 */
export function toggleGlass(state, current) {
  if (state.glassSaved) {
    return { state: { glassSaved: null }, material: state.glassSaved, glassOn: true };
  }
  const opaque = {
    glass: {
      ...current.glass,
      preset: "custom",
      opacity: 1,
      blur: 0,
      tintStrength: 1,
      rim: 0,
      noise: 0,
      glow: 0,
    },
    motion: current.motion,
  };
  return {
    state: { glassSaved: structuredClone(current) },
    material: opaque,
    glassOn: false,
  };
}

/** Capture current surfaces+material as a scene; duplicate ids refused. */
export function captureScene(scenes, id, name, surfaces, material) {
  if (!/^[a-z0-9][a-z0-9_-]*$/.test(id)) return { error: "bad-id" };
  if ((scenes ?? []).some((scene) => scene.id === id)) return { error: "duplicate" };
  const scene = {
    id,
    name,
    surfaces: structuredClone(surfaces ?? []),
    material: material ? structuredClone(material) : null,
  };
  return { scenes: [...(scenes ?? []), scene], scene };
}

/** Apply a scene in one click; unknown id is an error, never a no-op. */
export function applyScene(scenes, id) {
  const scene = (scenes ?? []).find((s) => s.id === id);
  if (!scene) return { error: "unknown-scene" };
  return {
    surfaces: structuredClone(scene.surfaces),
    material: scene.material ? structuredClone(scene.material) : null,
    activeScene: scene.id,
  };
}
