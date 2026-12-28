export interface Oklab {
  l: number;
  a: number;
  b: number;
}
export interface ColorSample {
  hex: string;
  weight: number;
}
export interface BlueprintColor {
  role: string;
  hex: string;
  locked?: boolean;
}
export function hexToOklab(hex: string): Oklab | null;
export function oklabToHex(color: Oklab): string;
export function oklabDistance(a: Oklab, b: Oklab): number;
export function paletteFromSamples(
  samples: ColorSample[],
  locks: { role: string; hex: string }[],
  count: number,
): { error?: string; palette?: { role: string; hex: string }[] };
export function blueprintDiff(
  currentPalette: BlueprintColor[],
  blueprint: { palette: BlueprintColor[] },
  overrides: string[],
): { field: string; from: string; to: string; protected: boolean }[];
export function applyBlueprint(
  currentPalette: BlueprintColor[],
  blueprint: { palette: BlueprintColor[] },
  overrides: string[],
): BlueprintColor[];
export function blueprintActiveContent(blueprint: Record<string, unknown>): boolean;
