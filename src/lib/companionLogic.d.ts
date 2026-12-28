export const EFFECT_FPS_MAX: number;
export const LOTTIE_MAX_BYTES: number;
export interface DeckTile {
  id: string;
  label: string;
  glyph: string;
  accent: string;
  actionId?: string;
  stateKind: string;
  stateKey?: string;
  requiresConfirm: boolean;
}
export interface DeckPage {
  id: string;
  label: string;
  context: string;
  columns: number;
  tiles: DeckTile[];
}
export interface CompanionDeck {
  enabled: boolean;
  device: string;
  idleAfterSeconds: number;
  pages: DeckPage[];
}
export interface AudioReactive {
  id: string;
  visual: string;
  source: string;
  bands: number;
  smoothing: number;
  accent: string;
  fpsCap: number;
  sleepAfterSeconds: number;
  audioOptIn: boolean;
  microphoneOptIn: boolean;
}
export interface ElasticDrag {
  enabled: boolean;
  stiffness: number;
  damping: number;
  maxStretchPx: number;
  resistance: number;
  respectReducedMotion: boolean;
}
export interface LottieWidget {
  id: string;
  label: string;
  assetName: string;
  declaredBytes: number;
  trigger: string;
  speed: number;
  loopRestAfterSeconds: number;
  staticOnReducedMotion: boolean;
}
export interface CompanionLayer {
  deck: CompanionDeck;
  audio: AudioReactive[];
  elastic: ElasticDrag;
  lottie: LottieWidget[];
}
export function defaultCompanionLayer(): CompanionLayer;
export function pageForContext(
  deck: CompanionDeck,
  ctx: { locked: boolean; meeting: boolean; agentActive: boolean; gaming: boolean; idleSeconds: number },
): DeckPage | null;
export function audioState(
  audio: AudioReactive,
  idleSeconds: number,
  gaming: boolean,
  locked: boolean,
  reducedMotion: boolean,
): string;
export function audioEffectiveFps(
  audio: AudioReactive,
  idleSeconds: number,
  gaming: boolean,
  locked: boolean,
  reducedMotion: boolean,
): number;
export function audioBars(level: number, bands: number): number[];
export function elasticStretch(elastic: ElasticDrag, overshootPx: number, reducedMotion: boolean): number;
export function springStep(
  elastic: ElasticDrag,
  offset: number,
  velocity: number,
  dtSeconds: number,
): [number, number];
export function lottieProgress(
  lottie: LottieWidget,
  elapsedSeconds: number,
  durationSeconds: number,
  reducedMotion: boolean,
): number;
export function validateCompanion(layer: CompanionLayer): string[];
export function planCompanionExport(layer: CompanionLayer): {
  errors: string[];
  files: { path: string; content: string }[];
  warnings: string[];
};
