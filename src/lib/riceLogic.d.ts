import type { RiceKeybind } from "./types";

export declare function normalizeChord(chord: string): string | null;
export declare function keybindConflicts(
  binds: RiceKeybind[],
): Map<string, string[]>;
export declare function conflictingBindIds(binds: RiceKeybind[]): Set<string>;
import type { LiveSystemData, WeatherReading } from "./types";

export declare function cpuPercent(
  prev: { total: number; idle: number } | null,
  cur: { total: number; idle: number } | null,
): number | null;
export declare function memUsedPercent(
  mem: { totalKb: number; availableKb: number } | null,
): number | null;
export declare function primaryInterface(
  interfaces: LiveSystemData["interfaces"],
): LiveSystemData["interfaces"][number] | null;
export declare function weatherConfig(
  settings: Record<string, unknown> | undefined,
): { latitude: number; longitude: number; locationName: string | null } | null;
export declare function liveChipText(
  kind: string,
  live: LiveSystemData | null,
  prevCpu: { total: number; idle: number } | null,
  now: Date | null,
  weather: WeatherReading | null,
): string | null;
