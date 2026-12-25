import type { PresetCard } from "./types";

export declare const HUE_FAMILIES: string[];

export declare function filterPresetCards(
  cards: PresetCard[],
  filter?: {
    query?: string;
    hueFamily?: string | null;
    darkOnly?: boolean | null;
    validOnly?: boolean;
  },
): PresetCard[];

export declare function suggestPresetId(name: string): string;
