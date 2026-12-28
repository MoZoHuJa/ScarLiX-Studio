export const MAX_SPACES: number;
export const SHADER_FPS_MAX: number;
export interface OverviewLayer {
  enabled: boolean;
  trigger: string;
  layout: string;
  zoomMin: number;
  zoomMax: number;
  zoomDefault: number;
  titlesAtZoom: number;
  liveAtZoom: number;
  search: boolean;
  showWindowTitles: boolean;
  maxWindows: number;
  animationMs: number;
  respectReducedMotion: boolean;
}
export interface Ambience {
  accent: string;
  tint: string;
  tintStrength: number;
  temperatureK: number;
  inactiveDim: number;
}
export interface TopicSpace {
  id: string;
  label: string;
  workspace: string;
  glyph: string;
  ambience: Ambience;
  topicLabel?: string;
  apps: string[];
}
export interface SpatialPin {
  id: string;
  widgetKind: string;
  scope: string;
  spaceId?: string;
  x: number;
  y: number;
}
export interface ShaderWallpaper {
  kind: string;
  reaction: string;
  fpsCap: number;
  sleepAfterSeconds: number;
  resolutionScale: number;
  audioOptIn: boolean;
  offInGaming: boolean;
  staticOnReducedMotion: boolean;
  colors: string[];
}
export interface SpatialLayer {
  overview: OverviewLayer;
  spaces: TopicSpace[];
  pins: SpatialPin[];
  shader: ShaderWallpaper;
}
export function defaultSpatialLayer(): SpatialLayer;
export function clampZoom(overview: OverviewLayer, zoom: number): number;
export function semanticLevel(overview: OverviewLayer, zoom: number): string;
export function effectiveAnimationMs(overview: OverviewLayer, reducedMotion: boolean): number;
export function shaderState(
  shader: ShaderWallpaper,
  idleSeconds: number,
  gaming: boolean,
  locked: boolean,
  reducedMotion: boolean,
): string;
export function effectiveFps(
  shader: ShaderWallpaper,
  idleSeconds: number,
  gaming: boolean,
  locked: boolean,
  reducedMotion: boolean,
): number;
export function validateSpatial(layer: SpatialLayer): string[];
export function planSpatialExport(layer: SpatialLayer): {
  errors: string[];
  files: { path: string; content: string }[];
  warnings: string[];
};
