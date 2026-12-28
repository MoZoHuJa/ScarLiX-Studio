import type {
  LayoutResult,
  ServiceWidgetCatalogEntry,
  WidgetContract,
} from "./types";

export interface CapabilityMirror {
  id: string;
  permission: string | null;
  backendOnly: boolean;
}
export const CAPABILITIES: CapabilityMirror[];
export const KNOWN_PERMISSIONS: string[];
export function serviceCatalog(): ServiceWidgetCatalogEntry[];
export function validateContract(value: unknown): string[];
export function referenceLayout(
  widthPx: number,
  heightPx: number,
  componentCount: number,
): LayoutResult | null;
export function withWasmLayout(value: WidgetContract): WidgetContract;
export interface LifecycleMirrorState {
  state: string;
  lastRefreshMs: number | null;
  lastVisibleMs: number | null;
  refreshCount: number;
}
export interface LifecycleMirrorDecision {
  state: string;
  shouldRun: boolean;
  shouldRefresh: boolean;
  reason: string;
}
export function lifecycleTick(
  state: LifecycleMirrorState,
  policy: WidgetContract["lifecycle"],
  nowMs: number,
  visible: boolean,
  inUse: boolean,
): { state: LifecycleMirrorState; decision: LifecycleMirrorDecision };
export function initialLifecycleState(): LifecycleMirrorState;
