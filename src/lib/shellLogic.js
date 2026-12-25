/**
 * Pure UI logic for shell switching (Milestone L1), kept dependency
 * free so it is unit-testable with `node --test`.
 *
 * The guard rules mirror the Rust core: execution is only offered
 * when the user explicitly confirmed stopping the current shell
 * (when a stop step exists) and the plan has no blockers. The core
 * re-checks everything; this only decides what the UI may offer.
 */

export function planNeedsStopConfirmation(plan) {
  return Boolean(
    plan?.steps?.some((step) => step.requiresConfirmation),
  );
}

export function canExecuteSwitch(plan, confirmedStopCurrent) {
  if (!plan || (plan.blockers?.length ?? 0) > 0) return false;
  if (planNeedsStopConfirmation(plan) && !confirmedStopCurrent) {
    return false;
  }
  return true;
}

export function verifiedActionCount(descriptor) {
  return (descriptor?.actions ?? []).filter(
    (binding) => binding.verified && binding.argv?.length,
  ).length;
}

export function supportLabel(status) {
  switch (status) {
    case "tested":
      return "tested version";
    case "untested":
      return "untested version";
    case "not-installed":
      return "not installed";
    default:
      return "support unknown";
  }
}

/** CSS variables theming the picker preview from the target tokens. */
export function targetPreviewVars(tokens) {
  const colors = tokens?.colors ?? {};
  const pick = (name, fallback) =>
    /^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(colors[name] ?? "") ? colors[name] : fallback;
  return {
    "--shell-preview-background": pick("background", "#10131c"),
    "--shell-preview-surface": pick("surface", "#191e2b"),
    "--shell-preview-elevated": pick("surfaceElevated", "#242b3b"),
    "--shell-preview-primary": pick("primary", "#9b87ff"),
    "--shell-preview-text": pick("text", "#f1f1f8"),
    "--shell-preview-muted": pick("textMuted", "#a7aec0"),
    "--shell-preview-border": pick("border", "#343c50"),
  };
}
