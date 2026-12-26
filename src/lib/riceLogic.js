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

/**
 * Live bar preview values (point 12), mirroring the Rust core
 * parsers in `live_data.rs`. The backend sends raw counters; the
 * CPU percentage needs two samples, so it is computed here from
 * the previous poll. Anything unknown returns null and the
 * preview keeps the widget label — never a faked number.
 */
export function cpuPercent(prev, cur) {
  if (!prev || !cur) return null;
  const total = cur.total - prev.total;
  if (!(total > 0)) return null;
  const idle = Math.min(Math.max(cur.idle - prev.idle, 0), total);
  return ((total - idle) * 100) / total;
}

export function memUsedPercent(mem) {
  if (!mem || !(mem.totalKb > 0)) return null;
  return ((mem.totalKb - mem.availableKb) * 100) / mem.totalKb;
}

export function primaryInterface(interfaces) {
  return (interfaces ?? []).find((i) => i.up && i.name !== "lo") ?? null;
}

/** Explicit opt-in weather config from widget settings, or null. */
export function weatherConfig(settings) {
  if (!settings || settings.weatherSource !== "open-meteo") return null;
  const { latitude, longitude } = settings;
  if (typeof latitude !== "number" || latitude < -90 || latitude > 90) return null;
  if (typeof longitude !== "number" || longitude < -180 || longitude > 180) return null;
  return {
    latitude,
    longitude,
    locationName:
      typeof settings.locationName === "string" && settings.locationName.trim()
        ? settings.locationName.trim()
        : null,
  };
}

/**
 * Live chip text for a bar item kind, or null to keep the label.
 * `live` is the backend snapshot, `prevCpu` the previous sample,
 * `now` a Date, `weather` an explicitly fetched reading or null.
 */
export function liveChipText(kind, live, prevCpu, now, weather) {
  switch (kind) {
    case "clock":
      return now
        ? `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`
        : null;
    case "date":
      return now
        ? `${now.getDate()}.${now.getMonth() + 1}.${now.getFullYear()}`
        : null;
    case "battery":
      return live?.battery
        ? `${live.battery.percent}%${live.battery.state === "charging" ? "+" : ""}`
        : null;
    case "network": {
      const iface = primaryInterface(live?.interfaces);
      return iface ? iface.name : null;
    }
    case "cpu": {
      const pct = cpuPercent(prevCpu, live?.cpu);
      return pct === null ? null : `${Math.round(pct)}%`;
    }
    case "ram":
    case "memory": {
      const pct = memUsedPercent(live?.mem);
      return pct === null ? null : `${Math.round(pct)}%`;
    }
    case "weather":
      return weather ? `${Math.round(weather.temperatureC)}°C` : null;
    default:
      return null;
  }
}
