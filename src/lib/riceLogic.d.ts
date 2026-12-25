import type { RiceKeybind } from "./types";

export declare function normalizeChord(chord: string): string | null;
export declare function keybindConflicts(
  binds: RiceKeybind[],
): Map<string, string[]>;
export declare function conflictingBindIds(binds: RiceKeybind[]): Set<string>;
