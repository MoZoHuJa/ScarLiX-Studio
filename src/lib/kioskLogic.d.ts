export const DEKKO_GRID_MAX: number;
export const DEKKO_DOCK_MAX: number;
export const PHONEBOX_PINNED_VERSION: string;
export interface KioskTile {
  id: string;
  label: string;
  glyph?: string;
  colours?: [string, string];
  tapActionId: string;
  holdActionId?: string;
  confirm: string;
}
export interface DeckPage {
  id: string;
  name: string;
  template: string;
  deviceId?: string;
  tiles: KioskTile[];
  dockTiles: KioskTile[];
  left?: string;
  right?: string;
  up?: string;
  down?: string;
  sensitive: boolean;
  optIn: boolean;
  showOnLock: boolean;
}
export interface DeviceProfile {
  id: string;
  label: string;
  kind: string;
  width: number;
  height: number;
  safeArea: { top: number; bottom: number; left: number; right: number };
  touchTargetPx: number;
  oled: boolean;
  pixelShift: boolean;
  dimAfterMinutes: number;
  canvasX: number;
  canvasY: number;
  beside?: string;
}
export interface RegisteredAction {
  id: string;
  label: string;
  kind: string;
  destructive: boolean;
}
export interface PushValue {
  id: string;
  label: string;
  valueType: string;
  sourceWidgetId: string;
  maxBytes: number;
  staleAfterSeconds: number;
  sensitive: boolean;
}
export interface KioskLayer {
  devices: DeviceProfile[];
  pages: DeckPage[];
  actions: RegisteredAction[];
  pushValues: PushValue[];
  timeRules: {
    standbyOnLock: boolean;
    standbyAfterIdleMinutes: number;
    darkAfterMinutes: number;
    musicPageOnPlay: boolean;
    agentWaitingPill: boolean;
  };
  parts: { tasks: boolean; meetings: boolean; recorder: boolean; musicLyrics: boolean };
  locale: string;
}
export interface KioskTheme {
  background: string;
  foreground: string;
  accent: string;
  red: string;
  orange: string;
  yellow: string;
  green: string;
  cyan: string;
  purple: string;
  glassOpacity: number;
  glassBlur: number;
  glassRadius: number;
}
export function defaultKioskLayer(): KioskLayer;
export const KIOSK_THEMES: Record<string, KioskTheme>;
export function validateKiosk(layer: KioskLayer): string[];
export interface PagePrivacy {
  pageId: string;
  shows: string[];
  leavesHome: string[];
  optIn: string[];
  sensitive: boolean;
  showOnLock: boolean;
}
export function privacyManifest(layer: KioskLayer): PagePrivacy[];
export function planKioskExport(
  layer: KioskLayer,
  theme: KioskTheme,
  bindings: { actionId: string; payload: string }[],
  confirmedIds: string[],
): {
  errors: string[];
  files: { path: string; content: string }[];
  included: string[];
  excluded: string[];
  warnings: string[];
};
