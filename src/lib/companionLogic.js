// Companion deck + advanced effects editor logic (Milestone Z),
// mirroring crates/scarlix-core/src/companion.rs for the editor
// preview. Design + export only: no LAN server, tiles carry
// action ids only, audio reads level only and sleeps to 0 fps,
// Lottie assets are user-supplied by plain name.

export const EFFECT_FPS_MAX = 60;
export const LOTTIE_MAX_BYTES = 2 * 1024 * 1024;

const PRIORITY = { normal: 0, idle: 1, gaming: 2, agent: 3, meeting: 4, lock: 5 };

export function defaultCompanionLayer() {
  const tile = (id, label, glyph, accent, actionId, stateKind, stateKey) => ({
    id, label, glyph, accent,
    ...(actionId ? { actionId } : {}),
    stateKind,
    ...(stateKey ? { stateKey } : {}),
    requiresConfirm: false,
  });
  return {
    deck: {
      enabled: true, device: "phone", idleAfterSeconds: 300,
      pages: [
        { id: "home", label: "Home", context: "normal", columns: 3, tiles: [
          tile("play", "Play/Pause", "play", "#a78bfa", "media-play-pause", "toggle", "media-playing"),
          tile("volume", "Volume", "volume", "#22d3ee", "volume-set", "slider", "volume"),
          tile("lock", "Lock PC", "lock", "#fb923c", "session-lock", "none", null),
        ]},
        { id: "meeting", label: "Meeting", context: "meeting", columns: 2, tiles: [
          tile("mute", "Mute mic", "mic-off", "#f87171", "mic-mute-toggle", "toggle", "mic-muted"),
          tile("camera", "Camera", "camera", "#4ade80", "camera-toggle", "toggle", "camera-on"),
        ]},
        { id: "agent", label: "Agent", context: "agent", columns: 2, tiles: [
          tile("agent-state", "Agent", "bot", "#a78bfa", null, "text", "agent-state"),
          tile("approve", "Approve", "check", "#4ade80", "agent-approve", "none", null),
        ]},
        { id: "locked", label: "Locked", context: "lock", columns: 1, tiles: [
          tile("clock", "Clock", "clock", "#94a3b8", null, "text", "clock"),
        ]},
      ],
    },
    audio: [{
      id: "desk-bars", visual: "bars", source: "output", bands: 24,
      smoothing: 0.6, accent: "#a78bfa", fpsCap: 30, sleepAfterSeconds: 60,
      audioOptIn: true, microphoneOptIn: false,
    }],
    elastic: {
      enabled: true, stiffness: 170, damping: 0.85, maxStretchPx: 48,
      resistance: 0.55, respectReducedMotion: true,
    },
    lottie: [{
      id: "pulse", label: "Pulse", assetName: "pulse.json",
      declaredBytes: 48000, trigger: "hover", speed: 1,
      loopRestAfterSeconds: 0, staticOnReducedMotion: true,
    }],
  };
}

// Lock always wins; never fall up into a more sensitive context.
export function pageForContext(deck, { locked, meeting, agentActive, gaming, idleSeconds }) {
  const wanted = locked ? "lock"
    : meeting ? "meeting"
    : agentActive ? "agent"
    : gaming ? "gaming"
    : idleSeconds >= deck.idleAfterSeconds ? "idle"
    : "normal";
  const candidates = deck.pages.filter((p) => PRIORITY[p.context] <= PRIORITY[wanted]);
  if (!candidates.length) return null;
  return candidates.reduce((a, b) => (PRIORITY[b.context] > PRIORITY[a.context] ? b : a));
}

export function audioState(audio, idleSeconds, gaming, locked, reducedMotion) {
  if (locked || gaming) return "off";
  if (reducedMotion) return "static";
  if (idleSeconds >= audio.sleepAfterSeconds) return "sleeping";
  return "active";
}

export function audioEffectiveFps(audio, idleSeconds, gaming, locked, reducedMotion) {
  return audioState(audio, idleSeconds, gaming, locked, reducedMotion) === "active"
    ? audio.fpsCap
    : 0;
}

// Deterministic centre-weighted bars, same profile as the core.
export function audioBars(level, bands) {
  const clamped = Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0;
  const n = Math.min(64, Math.max(1, Math.round(bands) || 1));
  return Array.from({ length: n }, (_, i) => {
    const x = n === 1 ? 0 : (i / (n - 1)) * 2 - 1;
    return Math.min(1, Math.max(0, clamped * (1 - 0.55 * x * x)));
  });
}

export function elasticStretch(elastic, overshootPx, reducedMotion) {
  if (!elastic.enabled || (reducedMotion && elastic.respectReducedMotion)) return 0;
  if (!Number.isFinite(overshootPx)) return 0;
  const resisted = overshootPx * (1 - elastic.resistance);
  return Math.min(elastic.maxStretchPx, Math.max(-elastic.maxStretchPx, resisted));
}

export function springStep(elastic, offset, velocity, dtSeconds) {
  if (![offset, velocity, dtSeconds].every(Number.isFinite)) return [0, 0];
  const dt = Math.min(0.05, Math.max(0, dtSeconds));
  const dampingCoeff = 2 * elastic.damping * Math.sqrt(elastic.stiffness);
  const accel = -elastic.stiffness * offset - dampingCoeff * velocity;
  const v = velocity + accel * dt;
  const o = offset + v * dt;
  return Math.abs(o) < 0.05 && Math.abs(v) < 0.5 ? [0, 0] : [o, v];
}

export function lottieProgress(lottie, elapsedSeconds, durationSeconds, reducedMotion) {
  if (reducedMotion && lottie.staticOnReducedMotion) return 0;
  if (!Number.isFinite(elapsedSeconds) || !Number.isFinite(durationSeconds) || durationSeconds <= 0)
    return 0;
  const t = Math.max(0, elapsedSeconds) * lottie.speed;
  if (lottie.trigger === "loop") {
    if (elapsedSeconds >= lottie.loopRestAfterSeconds) return 1;
    return (t / durationSeconds) % 1;
  }
  return Math.min(1, Math.max(0, t / durationSeconds));
}

const HEX = /^#[0-9a-fA-F]{6}$/;
const ID = /^[a-z0-9][a-z0-9_-]*$/;
const ASSET = /^[A-Za-z0-9._-]+\.json$/;

export function validateCompanion(layer) {
  const errors = [];
  const deck = layer.deck;
  if (!(deck.idleAfterSeconds >= 1 && deck.idleAfterSeconds <= 3600))
    errors.push("deck.idleAfterSeconds: must be 1..=3600");
  if (deck.pages.length > 16) errors.push("deck.pages: at most 16 pages");
  const contexts = new Set();
  for (const [i, page] of deck.pages.entries()) {
    const p = `deck.pages[${i}]`;
    if (!ID.test(page.id)) errors.push(`${p}.id: slug id required`);
    if (contexts.has(page.context)) errors.push(`${p}.context: one page per context`);
    contexts.add(page.context);
    if (!(page.columns >= 1 && page.columns <= 8)) errors.push(`${p}.columns: must be 1..=8`);
    if (page.tiles.length > 48) errors.push(`${p}.tiles: at most 48 tiles per page`);
    for (const [j, tile] of page.tiles.entries()) {
      const tp = `${p}.tiles[${j}]`;
      if (!ID.test(tile.id)) errors.push(`${tp}.id: slug id required`);
      if (!HEX.test(tile.accent)) errors.push(`${tp}.accent: hex colour`);
      if (tile.actionId && !ID.test(tile.actionId))
        errors.push(`${tp}.actionId: registered action id only, never a command, URL or path`);
      if (tile.stateKind !== "none" && !tile.stateKey)
        errors.push(`${tp}.stateKey: state display needs a push-value key`);
      if (page.context === "lock" && tile.actionId)
        errors.push(`${tp}.actionId: lock page is display-only; no actions on a locked PC`);
    }
  }
  for (const [i, a] of layer.audio.entries()) {
    const p = `audio[${i}]`;
    if (!(a.bands >= 1 && a.bands <= 64)) errors.push(`${p}.bands: must be 1..=64`);
    if (!(a.smoothing >= 0 && a.smoothing <= 0.95)) errors.push(`${p}.smoothing: must be 0..=0.95`);
    if (!HEX.test(a.accent)) errors.push(`${p}.accent: hex colour`);
    if (!(a.fpsCap >= 1 && a.fpsCap <= EFFECT_FPS_MAX)) errors.push(`${p}.fpsCap: must be 1..=60`);
    if (!(a.sleepAfterSeconds >= 1 && a.sleepAfterSeconds <= 3600))
      errors.push(`${p}.sleepAfterSeconds: must sleep after idle; 0 fps at rest`);
    if (!a.audioOptIn) errors.push(`${p}.audioOptIn: audio reaction requires explicit opt-in`);
    if (a.source === "input" && !a.microphoneOptIn)
      errors.push(`${p}.microphoneOptIn: microphone input requires its own separate opt-in`);
  }
  const e = layer.elastic;
  if (!(e.stiffness >= 20 && e.stiffness <= 400)) errors.push("elastic.stiffness: must be 20..=400");
  if (!(e.damping >= 0.2 && e.damping <= 1.5)) errors.push("elastic.damping: must be 0.2..=1.5");
  if (!(e.maxStretchPx >= 0 && e.maxStretchPx <= 120))
    errors.push("elastic.maxStretchPx: must be 0..=120 px; stretch is bounded");
  if (!(e.resistance >= 0 && e.resistance <= 0.9)) errors.push("elastic.resistance: must be 0..=0.9");
  for (const [i, l] of layer.lottie.entries()) {
    const p = `lottie[${i}]`;
    if (!ASSET.test(l.assetName) || l.assetName.includes(".."))
      errors.push(`${p}.assetName: plain .json file name only, never a path or URL`);
    if (!(l.declaredBytes >= 1 && l.declaredBytes <= LOTTIE_MAX_BYTES))
      errors.push(`${p}.declaredBytes: declared size must be 1..=2 MiB`);
    if (!(l.speed >= 0.25 && l.speed <= 2)) errors.push(`${p}.speed: must be 0.25..=2.0`);
    if (l.trigger === "loop" && !(l.loopRestAfterSeconds >= 1 && l.loopRestAfterSeconds <= 3600))
      errors.push(`${p}.loopRestAfterSeconds: looping lottie must rest; 0 fps at rest`);
  }
  return errors;
}

export function planCompanionExport(layer) {
  const errors = validateCompanion(layer);
  if (errors.length) return { errors, files: [], warnings: [] };
  const warnings = [
    "deck export only: Studio runs no LAN server and opens no listener; pairing and transport belong to the companion runtime (Z1 Dekko/PhoneBox path or a future approved Z2)",
    "tiles carry registered action ids and typed state keys only; commands and tokens never leave the PC",
    "audio widgets read level only and sleep to 0 fps at idle, on lock and in gaming mode",
    "lottie assets are referenced by name and supplied by the user with their own licence; nothing is embedded or fetched",
  ];
  if (layer.audio.some((a) => a.source === "input"))
    warnings.push("microphone input widget present: level only, separate opt-in recorded in the export");
  const files = [
    {
      path: "companion/deck.json",
      content: JSON.stringify({ format: "scarlix.companion-deck", version: "1.0.0", deck: layer.deck }, null, 2) + "\n",
    },
    {
      path: "companion/effects.json",
      content: JSON.stringify({ format: "scarlix.effects", version: "1.0.0", audio: layer.audio, elastic: layer.elastic, lottie: layer.lottie }, null, 2) + "\n",
    },
    {
      path: "companion/README.md",
      content:
        "# Companion deck + effects export (Milestone Z)\n\n" +
        "Studio starts no server and applies nothing. Pairing, transport and\n" +
        "revocation belong to the companion runtime; live behaviour with a real\n" +
        "phone/tablet is a hardware gate, not claimed by this export.\n",
    },
  ];
  return { errors: [], files, warnings };
}
