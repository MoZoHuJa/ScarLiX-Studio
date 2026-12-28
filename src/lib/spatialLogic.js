// Spatial desktop runtime editor logic (Milestone Y), mirroring
// crates/scarlix-core/src/spatial.rs for the editor preview.
// The overview zooms cards, never live windows; the shader
// wallpaper sleeps to exactly 0 fps at rest.

export const MAX_SPACES = 24;
export const SHADER_FPS_MAX = 60;

export function defaultSpatialLayer() {
  const space = (id, label, workspace, glyph, accent, tint, topicLabel, apps) => ({
    id, label, workspace, glyph,
    ambience: { accent, tint, tintStrength: 0.18, temperatureK: 4500, inactiveDim: 0.15 },
    topicLabel, apps,
  });
  return {
    overview: {
      enabled: true, trigger: "shortcut", layout: "canvas",
      zoomMin: 0.25, zoomMax: 3.0, zoomDefault: 0.8,
      titlesAtZoom: 0.7, liveAtZoom: 1.4,
      search: true, showWindowTitles: true, maxWindows: 64,
      animationMs: 220, respectReducedMotion: true,
    },
    spaces: [
      space("dev", "Dev", "dev", "code", "#a78bfa", "#2a1e4f", "ScarLiX Studio", ["code", "alacritty", "firefox"]),
      space("gaming", "Gaming", "gaming", "gamepad", "#fb923c", "#3a1c0d", "Games", ["steam"]),
      space("family", "Family", "family", "home", "#4ade80", "#123524", "Family", ["firefox"]),
    ],
    pins: [
      { id: "clock-hud", widgetKind: "clock", scope: "screen", x: 1480, y: 24 },
      { id: "sysmon-dev", widgetKind: "sysmon", scope: "canvas", spaceId: "dev", x: 120, y: 640 },
    ],
    shader: {
      kind: "aurora", reaction: "pointer", fpsCap: 30,
      sleepAfterSeconds: 60, resolutionScale: 0.5,
      audioOptIn: false, offInGaming: true, staticOnReducedMotion: true,
      colors: ["#1b1035", "#6d28d9", "#22d3ee"],
    },
  };
}

export function clampZoom(overview, zoom) {
  if (!Number.isFinite(zoom)) return overview.zoomDefault;
  return Math.min(overview.zoomMax, Math.max(overview.zoomMin, zoom));
}

export function semanticLevel(overview, zoom) {
  const z = clampZoom(overview, zoom);
  if (z >= overview.liveAtZoom) return "live";
  if (z >= overview.titlesAtZoom) return "titles";
  return "cards";
}

export function effectiveAnimationMs(overview, reducedMotion) {
  if (!overview.enabled || (reducedMotion && overview.respectReducedMotion)) return 0;
  return overview.animationMs;
}

// Pure power decision, same order as the core: off conditions,
// reduced motion, idle sleep, then active.
export function shaderState(shader, idleSeconds, gaming, locked, reducedMotion) {
  if (shader.kind === "none" || locked || (gaming && shader.offInGaming)) return "off";
  if (reducedMotion && shader.staticOnReducedMotion) return "static";
  if (idleSeconds >= shader.sleepAfterSeconds) return "sleeping";
  return "active";
}

export function effectiveFps(shader, idleSeconds, gaming, locked, reducedMotion) {
  return shaderState(shader, idleSeconds, gaming, locked, reducedMotion) === "active"
    ? shader.fpsCap
    : 0;
}

const HEX = /^#[0-9a-fA-F]{6}$/;
const ID = /^[a-z0-9][a-z0-9_-]*$/;
const APP = /^[A-Za-z0-9._+-]+$/;

export function validateSpatial(layer) {
  const errors = [];
  const o = layer.overview;
  if (!(o.zoomMin >= 0.1 && o.zoomMin <= 1)) errors.push("overview.zoomMin: must be 0.1..=1.0");
  if (!(o.zoomMax >= 1 && o.zoomMax <= 8)) errors.push("overview.zoomMax: must be 1.0..=8.0");
  if (o.zoomMin >= o.zoomMax) errors.push("overview.zoomMin: must be below zoomMax");
  if (o.titlesAtZoom < o.zoomMin || o.liveAtZoom <= o.titlesAtZoom)
    errors.push("overview.titlesAtZoom: semantic thresholds must increase");
  if (o.liveAtZoom > o.zoomMax) errors.push("overview.liveAtZoom: must not exceed zoomMax");
  if (!(o.maxWindows >= 1 && o.maxWindows <= 256)) errors.push("overview.maxWindows: must be 1..=256");
  if (o.animationMs > 2000) errors.push("overview.animationMs: must be at most 2000 ms");

  if (layer.spaces.length > MAX_SPACES) errors.push("spaces: at most 24 spaces");
  const spaceIds = new Set();
  for (const [i, space] of layer.spaces.entries()) {
    const p = `spaces[${i}]`;
    if (!ID.test(space.id) || spaceIds.has(space.id)) errors.push(`${p}.id: unique slug id required`);
    spaceIds.add(space.id);
    if (!space.label?.trim()) errors.push(`${p}.label: required`);
    if (!space.workspace?.trim()) errors.push(`${p}.workspace: required`);
    if (!HEX.test(space.ambience.accent)) errors.push(`${p}.ambience.accent: hex colour`);
    if (!HEX.test(space.ambience.tint)) errors.push(`${p}.ambience.tint: hex colour`);
    if (!(space.ambience.tintStrength >= 0 && space.ambience.tintStrength <= 1))
      errors.push(`${p}.ambience.tintStrength: must be 0..=1`);
    if (!(space.ambience.temperatureK >= 2700 && space.ambience.temperatureK <= 6500))
      errors.push(`${p}.ambience.temperatureK: must be 2700..=6500 K`);
    if (space.topicLabel && space.topicLabel.includes("://"))
      errors.push(`${p}.topicLabel: a label only, never a URL`);
    for (const app of space.apps ?? []) {
      if (!APP.test(app)) errors.push(`${p}.apps: plain application names only`);
    }
  }

  const pinIds = new Set();
  for (const [i, pin] of layer.pins.entries()) {
    const p = `pins[${i}]`;
    if (!ID.test(pin.id) || pinIds.has(pin.id)) errors.push(`${p}.id: unique slug id required`);
    pinIds.add(pin.id);
    if (pin.spaceId && !spaceIds.has(pin.spaceId))
      errors.push(`${p}.spaceId: references an unknown space`);
  }

  const s = layer.shader;
  if (s.kind !== "none") {
    if (!(s.fpsCap >= 1 && s.fpsCap <= SHADER_FPS_MAX))
      errors.push("shader.fpsCap: animated shader needs an fps cap of 1..=60");
    if (!(s.sleepAfterSeconds >= 1 && s.sleepAfterSeconds <= 3600))
      errors.push("shader.sleepAfterSeconds: animated shader must sleep after idle; 0 frames at rest");
    if (s.colors.length < 2 || s.colors.length > 6) errors.push("shader.colors: 2..=6 colours");
    for (const color of s.colors) if (!HEX.test(color)) errors.push("shader.colors: hex colours only");
  }
  if (!(s.resolutionScale >= 0.25 && s.resolutionScale <= 1))
    errors.push("shader.resolutionScale: must be 0.25..=1.0");
  if (s.reaction === "audio" && !s.audioOptIn)
    errors.push("shader.audioOptIn: audio reaction requires explicit opt-in");
  return errors;
}

// Deterministic export preview, same shape as the core plan.
export function planSpatialExport(layer) {
  const errors = validateSpatial(layer);
  if (errors.length) return { errors, files: [], warnings: [] };
  const warnings = [
    "overview zooms workspace/window cards, not live windows; live-window zoom needs a canvas compositor (driftwm)",
    "shader wallpaper renders only while active and sleeps to 0 fps at idle, on lock and in gaming mode",
  ];
  if (layer.overview.layout === "cube-visual")
    warnings.push("cube is a visual overview metaphor only, not bound to any compositor fork");
  if (layer.shader.reaction === "audio")
    warnings.push("audio reaction reads the output level only; no recording, no network");
  const cards = layer.spaces
    .map((s) => `        SpaceCard { label: ${JSON.stringify(s.label)}; workspace: ${JSON.stringify(s.workspace)}; accent: ${JSON.stringify(s.ambience.accent)} }`)
    .join("\n");
  const files = [
    {
      path: "quickshell/scarlix-overview.qml",
      content:
        "// Generated by ScarLiX Studio (Milestone Y). Overview overlay:\n" +
        "// zooms cards, never live windows. Reduced motion = instant cut.\n" +
        "import QtQuick\nimport Quickshell\nimport Quickshell.Wayland\n\n" +
        "PanelWindow {\n    visible: false // toggled by the overview shortcut\n" +
        `    property real zoom: ${layer.overview.zoomDefault}\n` +
        `    property real zoomMin: ${layer.overview.zoomMin}\n` +
        `    property real zoomMax: ${layer.overview.zoomMax}\n` +
        `    property int animationMs: ${layer.overview.animationMs}\n` +
        `    Row {\n        spacing: 24\n${cards}\n    }\n}\n`,
    },
    {
      path: "spatial/spaces.json",
      content: JSON.stringify(
        { format: "scarlix.spatial", version: "1.0.0", ...layer },
        null,
        2,
      ) + "\n",
    },
    {
      path: "spatial/wallpaper.frag",
      content:
        `// Generated by ScarLiX Studio (Milestone Y). ${layer.shader.kind} shader wallpaper.\n` +
        `// Host contract: stop rendering when idle > ${layer.shader.sleepAfterSeconds}s, on lock,\n` +
        `// in gaming mode, or as one static frame under reduced motion.\n` +
        `// Active fps cap: ${layer.shader.fpsCap}. Resolution scale: ${layer.shader.resolutionScale}.\n`,
    },
    {
      path: "spatial/README.md",
      content:
        "# Spatial desktop export (Milestone Y)\n\n" +
        "Overview zooms cards, not live windows. Shader sleeps to 0 fps at rest.\n" +
        "Nothing is applied automatically; live Vega 11 behaviour is a hardware gate.\n",
    },
  ];
  return { errors: [], files, warnings };
}
