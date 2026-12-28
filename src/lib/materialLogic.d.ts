export interface GlassMaterial {
  opacity: number;
  blur: number;
  tint: string;
  tintStrength: number;
  rim: number;
  noise: number;
  glow: number;
  radius: number;
}

export interface MotionMaterial {
  stiffness: number;
  damping: number;
  mass: number;
  durationMs: number;
  reducedMotion?: boolean;
  gamingFallback?: boolean;
}

export type GlassPresetName = "milky" | "dark" | "light-table";
export type MotionPresetName = "calm" | "spring" | "snappy" | "none";

export declare const GLASS_PRESETS: Record<GlassPresetName, GlassMaterial>;
export declare const MOTION_PRESETS: Record<MotionPresetName, MotionMaterial>;

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

export type GlassInput = GlassPresetName | Partial<GlassMaterial> | null | undefined;
export type MotionInput =
  | MotionPresetName
  | Partial<MotionMaterial>
  | null
  | undefined;

export declare function hexToRgb(hex: string): Rgb | null;
export declare function rgbToHex(r: number, g: number, b: number): string;
export declare function rgbToHex(rgb: Rgb): string;
export declare function compositeOver(
  glass: GlassInput,
  backdropHex: string,
): string;
export declare function relativeLuminance(color: string | Rgb): number;
export declare function contrastRatio(
  foreground: string | Rgb,
  background: string | Rgb,
): number;
export declare function readability(
  glass: GlassInput,
  textHex: string,
): {
  overLight: number;
  overDark: number;
  passesAaLight: boolean;
  passesAaDark: boolean;
};

export interface MaterialInput {
  glass?: GlassInput;
  motion?: MotionInput;
  reducedMotion?: boolean;
  gamingFallback?: boolean;
}

export interface ResolvedMaterial {
  glass: GlassMaterial;
  motion: MotionMaterial;
  blurDegraded: boolean;
  motionDisabled: boolean;
}

export declare function resolveMaterial(
  material: MaterialInput | null | undefined,
  options?: {
    blurSupported?: boolean;
    gaming?: boolean;
    reducedMotion?: boolean;
  },
): ResolvedMaterial;

export interface GlassCss {
  background: string;
  backdropFilter: string;
  borderRadius: string;
  border: string;
  boxShadow: string;
  "--scarlix-glass-noise": string;
}

export declare function glassCss(
  glass: GlassInput,
  blurSupported?: boolean,
): GlassCss;
export declare function springEasing(motion: MotionInput): string;
