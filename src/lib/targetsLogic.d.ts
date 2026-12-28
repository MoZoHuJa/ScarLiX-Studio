import type {
  CapabilityCell,
  Degradation,
  SupportLevel,
  TargetCapabilities,
} from "./types";

export const SUPPORT_LEVELS: SupportLevel[];
export function capabilityColumns(
  matrix: TargetCapabilities[] | null | undefined,
): string[];
export function cellFor(
  target: TargetCapabilities | null | undefined,
  capability: string,
): CapabilityCell;
export function supportCounts(
  target: TargetCapabilities | null | undefined,
): Record<SupportLevel, number>;
export function degradationSummary(
  degradations: Degradation[] | null | undefined,
): Degradation[];
export function zoomCapableTargets(
  matrix: TargetCapabilities[] | null | undefined,
): string[];
