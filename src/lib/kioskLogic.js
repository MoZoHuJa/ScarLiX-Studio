// Kiosk / companion deck editor logic (Milestone Z1), mirroring
// crates/scarlix-core/src/kiosk.rs for the editor preview. The
// portable layer carries registered action ids only; local
// payloads reach an export solely for explicitly confirmed ids.

export const DEKKO_GRID_MAX = 12;
export const DEKKO_DOCK_MAX = 6;
export const PHONEBOX_PINNED_VERSION = "0.13";

const DEKKO_KEY = {
  "open-app": "app",
  "open-url": "url",
  "open-path": "path",
  keys: "keys",
  "user-command": "run",
};

export function defaultKioskLayer() {
  const tile = (id, label, glyph, tapActionId) => ({
    id, label, glyph, tapActionId, confirm: "none",
  });
  const page = (id, name, template, extra = {}) => ({
    id, name, template, deviceId: "phone", tiles: [], dockTiles: [],
    sensitive: false, optIn: false, showOnLock: false, ...extra,
  });
  return {
    devices: [
      {
        id: "phone", label: "Phone", kind: "phone-landscape",
        width: 915, height: 412, safeArea: { top: 0, bottom: 0, left: 0, right: 0 },
        touchTargetPx: 56, oled: true, pixelShift: true, dimAfterMinutes: 5,
        canvasX: 1240, canvasY: 560,
      },
      {
        id: "tablet", label: "Tablet", kind: "tablet-split",
        width: 1280, height: 800, safeArea: { top: 0, bottom: 0, left: 0, right: 0 },
        touchTargetPx: 56, oled: false, pixelShift: false, dimAfterMinutes: 10,
        canvasX: 1240, canvasY: 120, beside: "auto",
      },
    ],
    pages: [
      page("shortcuts", "Shortcuts", "shortcuts", {
        tiles: [
          tile("terminal", "Terminal", "terminal", "open-terminal"),
          tile("browser", "Browser", "globe", "open-browser"),
          tile("editor", "Editor", "code", "open-editor"),
          tile("files", "Files", "folder", "open-files"),
        ],
        dockTiles: [tile("music", "Music", "music", "open-music")],
        right: "music", up: "controls", down: "standby",
      }),
      page("controls", "Controls", "controls", { down: "shortcuts" }),
      page("standby", "Standby", "standby", { up: "shortcuts", showOnLock: true }),
      page("music", "Music", "music", {
        left: "shortcuts", up: "controls", down: "standby",
      }),
    ],
    actions: [
      { id: "open-terminal", label: "Open terminal", kind: "open-app", destructive: false },
      { id: "open-browser", label: "Open browser", kind: "open-app", destructive: false },
      { id: "open-editor", label: "Open editor", kind: "open-app", destructive: false },
      { id: "open-files", label: "Open files", kind: "open-app", destructive: false },
      { id: "open-music", label: "Open music", kind: "open-app", destructive: false },
      { id: "lock-pc", label: "Lock PC", kind: "system", destructive: true },
    ],
    pushValues: [
      {
        id: "cpu", label: "CPU", valueType: "percent", sourceWidgetId: "system",
        maxBytes: 1024, staleAfterSeconds: 10, sensitive: false,
      },
      {
        id: "weather", label: "Weather", valueType: "text", sourceWidgetId: "weather",
        maxBytes: 4096, staleAfterSeconds: 1800, sensitive: false,
      },
    ],
    timeRules: {
      standbyOnLock: true, standbyAfterIdleMinutes: 10, darkAfterMinutes: 30,
      musicPageOnPlay: true, agentWaitingPill: true,
    },
    parts: { tasks: false, meetings: false, recorder: false, musicLyrics: false },
    locale: "sk-SK",
  };
}

export const KIOSK_THEMES = {
  violet: {
    background: "#14101f", foreground: "#ece7fb", accent: "#8b7cf6",
    red: "#e5484d", orange: "#f76b15", yellow: "#ffd60a",
    green: "#46a758", cyan: "#00a2c7", purple: "#8e4ec6",
    glassOpacity: 0.82, glassBlur: 22, glassRadius: 24,
  },
  ember: {
    background: "#1c120c", foreground: "#f7e8dc", accent: "#e07a3f",
    red: "#e5484d", orange: "#f76b15", yellow: "#ffb224",
    green: "#46a758", cyan: "#12a594", purple: "#9e6bc7",
    glassOpacity: 0.85, glassBlur: 18, glassRadius: 20,
  },
  forest: {
    background: "#0e1a14", foreground: "#e2f2e6", accent: "#4caf7d",
    red: "#e5484d", orange: "#e08a3c", yellow: "#e3c341",
    green: "#46a758", cyan: "#3aa6a0", purple: "#7d6bc7",
    glassOpacity: 0.85, glassBlur: 18, glassRadius: 20,
  },
  sand: {
    background: "#0b1c22", foreground: "#dff4f6", accent: "#2ec4c6",
    red: "#e5484d", orange: "#f08c4a", yellow: "#ffd60a",
    green: "#3fae7a", cyan: "#22b8cf", purple: "#7c6cf0",
    glassOpacity: 0.7, glassBlur: 28, glassRadius: 26,
  },
};

/** Editor-side validation mirroring the core hard rules. */
export function validateKiosk(layer) {
  const errors = [];
  const actions = new Map(layer.actions.map((a) => [a.id, a]));
  const pageIds = new Set(layer.pages.map((p) => p.id));
  for (const device of layer.devices) {
    if (device.touchTargetPx < 40) {
      errors.push(`${device.id}: touch target below 40px`);
    }
  }
  let tilePages = 0;
  for (const page of layer.pages) {
    if (page.template === "shortcuts" || page.template === "custom") tilePages += 1;
    if (page.sensitive && !page.optIn) errors.push(`${page.id}: sensitive page is opt-in only`);
    if (page.sensitive && page.showOnLock) {
      errors.push(`${page.id}: sensitive content must not show on lock`);
    }
    if (page.tiles.length > DEKKO_GRID_MAX) errors.push(`${page.id}: grid over ${DEKKO_GRID_MAX}`);
    if (page.dockTiles.length > DEKKO_DOCK_MAX) errors.push(`${page.id}: dock over ${DEKKO_DOCK_MAX}`);
    for (const dir of ["left", "right", "up", "down"]) {
      if (page[dir] && !pageIds.has(page[dir])) {
        errors.push(`${page.id}.${dir}: unknown neighbour ${page[dir]}`);
      }
    }
    for (const tile of [...page.tiles, ...page.dockTiles]) {
      for (const actionId of [tile.tapActionId, tile.holdActionId]) {
        if (!actionId) continue;
        const action = actions.get(actionId);
        if (!action) errors.push(`${tile.id}: unknown action ${actionId}`);
        else if (action.destructive && tile.confirm === "none") {
          errors.push(`${tile.id}: destructive action ${actionId} needs confirmation`);
        }
      }
    }
  }
  if (tilePages > 5) errors.push(`too many tile pages for Dekko: ${tilePages}`);
  for (const value of layer.pushValues) {
    if (value.maxBytes < 1 || value.maxBytes > 65536) {
      errors.push(`${value.id}: push value over the 64 KiB limit`);
    }
  }
  return errors;
}

export function privacyManifest(layer) {
  return layer.pages.map((page) => {
    const shows = [`${page.name} tiles and labels`];
    const leavesHome = [];
    const optIn = [];
    if (page.template === "tasks") shows.push("task titles");
    if (page.template === "agents") shows.push("AI session names and limits");
    if (page.template === "standby") {
      shows.push("clock and weather");
      if (layer.parts.meetings) {
        shows.push("meeting titles");
        optIn.push("meetings");
      }
    }
    if (page.template === "music") {
      shows.push("track title and cover");
      if (layer.parts.musicLyrics) {
        leavesHome.push("lyrics request to lrclib.net while open");
        optIn.push("music lyrics");
      }
    }
    if (page.template === "controls") shows.push("volume, outputs, system stats");
    if (page.sensitive) optIn.push("sensitive page");
    return {
      pageId: page.id, shows, leavesHome, optIn,
      sensitive: page.sensitive, showOnLock: page.showOnLock,
    };
  });
}

/**
 * Deterministic Dekko export preview. Bindings are local payloads;
 * only confirmed action ids are included, the rest are reported.
 */
export function planKioskExport(layer, theme, bindings, confirmedIds) {
  const errors = validateKiosk(layer);
  if (errors.length) return { errors, files: [], included: [], excluded: [], warnings: [] };
  const actions = new Map(layer.actions.map((a) => [a.id, a]));
  const bindingMap = new Map(bindings.map((b) => [b.actionId, b.payload]));
  const included = [];
  const excluded = [];
  const warnings = [];
  const item = (tile) => {
    const action = actions.get(tile.tapActionId);
    if (!action) return null;
    const key = DEKKO_KEY[action.kind];
    if (!key) {
      excluded.push(action.id);
      warnings.push(`${action.id}: ${action.kind} is handled by Dekko Controls`);
      return null;
    }
    if (!confirmedIds.includes(action.id)) {
      excluded.push(action.id);
      warnings.push(`${action.id}: payload not explicitly confirmed`);
      return null;
    }
    const payload = bindingMap.get(action.id);
    if (!payload || !payload.trim()) {
      excluded.push(action.id);
      warnings.push(`${action.id}: confirmed but no local payload bound`);
      return null;
    }
    included.push(action.id);
    const out = { name: tile.label };
    if (tile.glyph) out.glyph = tile.glyph;
    if (tile.colours) out.colours = tile.colours;
    out[key] = payload;
    return out;
  };
  const tilePages = layer.pages.filter(
    (p) => p.template === "shortcuts" || p.template === "custom",
  );
  const shortcuts = {};
  if (tilePages.length) {
    shortcuts.grid = tilePages[0].tiles.map(item).filter(Boolean);
    if (tilePages[0].dockTiles.length) {
      shortcuts.dock = tilePages[0].dockTiles.map(item).filter(Boolean);
    }
    const more = tilePages.slice(1).map((page) => {
      const entry = { name: page.name, grid: page.tiles.map(item).filter(Boolean) };
      if (page.dockTiles.length) entry.dock = page.dockTiles.map(item).filter(Boolean);
      return entry;
    });
    if (more.length) shortcuts.more = more;
  }
  const tablet = layer.devices.find((d) => d.kind === "tablet-split");
  const config = {
    $comment:
      `Generated by ScarLiX Studio kiosk editor (Z1). Dekko pins PhoneBox ` +
      `${PHONEBOX_PINNED_VERSION}. Studio opened no server; pairing belongs to PhoneBox.`,
    locale: layer.locale,
    theme: {
      background: theme.background, foreground: theme.foreground, accent: theme.accent,
      red: theme.red, orange: theme.orange, yellow: theme.yellow,
      green: theme.green, cyan: theme.cyan, purple: theme.purple,
    },
    shortcuts,
    tasks: { enabled: layer.parts.tasks },
    meetings: { enabled: layer.parts.meetings },
    recorder: { enabled: layer.parts.recorder },
    music: { lyrics: layer.parts.musicLyrics, openPage: layer.timeRules.musicPageOnPlay },
    tablet: { beside: tablet?.beside ?? "auto" },
    standby: {
      onLock: layer.timeRules.standbyOnLock,
      whenAway: layer.timeRules.standbyAfterIdleMinutes,
      darkAfter: layer.timeRules.darkAfterMinutes,
      quotes: [],
    },
    popups: { sessions: layer.timeRules.agentWaitingPill },
  };
  const uniq = (list) => [...new Set(list)].sort();
  return {
    errors: [],
    files: [
      { path: "dekko/config.json", content: `${JSON.stringify(config, null, 2)}\n` },
      {
        path: "privacy-manifest.json",
        content: `${JSON.stringify({ pages: privacyManifest(layer) }, null, 2)}\n`,
      },
    ],
    included: uniq(included),
    excluded: uniq(excluded),
    warnings: uniq(warnings),
  };
}
