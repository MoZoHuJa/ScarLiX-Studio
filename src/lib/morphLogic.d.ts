export interface MorphState {
  width: number;
  height: number;
  radius: number;
}
export interface WidgetSlot {
  widget: string;
  syncGroup?: string;
}
export interface MorphSurface {
  id: string;
  kind: string;
  label: string;
  collapsed: MorphState;
  expanded: MorphState;
  trigger: string;
  monitor?: string;
  widgets: WidgetSlot[];
}
export interface Scene {
  id: string;
  name: string;
  surfaces: MorphSurface[];
  material: unknown;
}
export const SURFACE_KINDS: string[];
export const MORPH_TRIGGERS: string[];
export function surfaceTemplates(): MorphSurface[];
export function interpolateState(from: MorphState, to: MorphState, t: number): MorphState;
export function morphEasing(t: number): number;
export function synchronizedWidgets(
  surfaces: MorphSurface[],
): Map<string, { surface: string; widget: string }[]>;
export function syncConflicts(surfaces: MorphSurface[]): string[];
export function toggleGlass(
  state: { glassSaved: unknown },
  current: { glass: Record<string, unknown>; motion: unknown },
): { state: { glassSaved: unknown }; material: unknown; glassOn: boolean };
export function captureScene(
  scenes: Scene[],
  id: string,
  name: string,
  surfaces: MorphSurface[],
  material: unknown,
): { error?: string; scenes?: Scene[]; scene?: Scene };
export function applyScene(
  scenes: Scene[],
  id: string,
): { error?: string; surfaces?: MorphSurface[]; material?: unknown; activeScene?: string };
