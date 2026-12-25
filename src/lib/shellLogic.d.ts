import type { ShellDescriptor, SwitchPlan, ThemeTokens } from "./types";

export declare function planNeedsStopConfirmation(
  plan: SwitchPlan | null,
): boolean;
export declare function canExecuteSwitch(
  plan: SwitchPlan | null,
  confirmedStopCurrent: boolean,
): boolean;
export declare function verifiedActionCount(
  descriptor: ShellDescriptor | null,
): number;
export declare function supportLabel(status: string): string;
export declare function targetPreviewVars(
  tokens: ThemeTokens | null,
): Record<string, string>;
