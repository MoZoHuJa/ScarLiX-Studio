import type { DisplayMode, OutputConfig } from "./types";

export declare function swapsAxes(transform: string): boolean;
export declare function logicalSize(output: OutputConfig): {
  width: number;
  height: number;
};
export declare function rect(output: OutputConfig): {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
};
export declare function collisions(
  outputs: OutputConfig[],
): [string, string][];
export declare function snapPosition(
  moving: OutputConfig,
  x: number,
  y: number,
  others: OutputConfig[],
  threshold?: number,
): { x: number; y: number };
export declare function fitTransform(
  outputs: OutputConfig[],
  boxWidth: number,
  boxHeight: number,
  padding?: number,
): { scale: number; offsetX: number; offsetY: number };
export declare function modeLabel(mode: DisplayMode): string;
export declare function refreshLabel(mode: DisplayMode): string;
