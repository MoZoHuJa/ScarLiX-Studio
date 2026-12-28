export interface ViewTransform {
  scale: number;
  tx: number;
  ty: number;
}

export interface Point {
  x: number;
  y: number;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface CanvasElement extends Rect {
  id: string;
  kind: "bar" | "window" | "widget" | "island" | "dock";
  label: string;
  z: number;
  locked: boolean;
}

export type SemanticZoom = "overview" | "normal" | "detail";

export declare function semanticZoom(scale: number): SemanticZoom;
export declare function zoomAt(
  view: ViewTransform,
  cursor: Point,
  factor: number,
): ViewTransform;
export declare function fitView(
  plateW: number,
  plateH: number,
  viewW: number,
  viewH: number,
  padding?: number,
): ViewTransform;
export declare function screenToWorld(view: ViewTransform, point: Point): Point;
export declare function worldToScreen(view: ViewTransform, point: Point): Point;
export declare function snapValue(
  value: number,
  grid: number | null | undefined,
  guides: number[] | null | undefined,
  threshold?: number,
): { value: number; guide: number | null };
export declare function snapRect<T extends Rect & { id?: string }>(
  rect: T,
  others: (Rect & { id?: string })[] | null | undefined,
  grid: number | null | undefined,
  threshold?: number,
): { rect: T; guides: { x: number[]; y: number[] } };
export declare function clampRectToPlate<T extends Rect>(
  rect: T,
  plateW: number,
  plateH: number,
): T;
export declare function bentoPack<T extends Rect>(
  elements: T[],
  plateW: number,
  plateH: number,
  gap?: number,
): T[];

export interface History<T> {
  push(state: T): void;
  undo(current: T): T | null;
  redo(current: T): T | null;
  canUndo(): boolean;
  canRedo(): boolean;
}

export declare function createHistory<T>(limit?: number): History<T>;
export declare function defaultCanvasElements(): CanvasElement[];
