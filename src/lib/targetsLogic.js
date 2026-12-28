/**
 * Capability / degradation matrix logic (Milestone X).
 *
 * Pure helpers over the backend matrix (`targets_matrix`):
 * column order, per-target support counts and the degradation
 * summary the editor shows before an export. No target facts are
 * invented here — the backend owns the matrix; this module only
 * shapes it for display.
 */

export const SUPPORT_LEVELS = ["supported", "partial", "unsupported", "unknown"];

/** Capability ids in first-seen (backend column) order. */
export function capabilityColumns(matrix) {
  const seen = [];
  for (const target of matrix ?? []) {
    for (const cell of target.cells ?? []) {
      if (!seen.includes(cell.capability)) seen.push(cell.capability);
    }
  }
  return seen;
}

/** Cell lookup; missing cell reads as unknown, never supported. */
export function cellFor(target, capability) {
  const cell = (target?.cells ?? []).find((c) => c.capability === capability);
  return cell ?? { capability, support: "unknown", degradation: "" };
}

/** Counts per support level for one target row. */
export function supportCounts(target) {
  const counts = { supported: 0, partial: 0, unsupported: 0, unknown: 0 };
  for (const cell of target?.cells ?? []) {
    if (cell.support in counts) counts[cell.support] += 1;
    else counts.unknown += 1;
  }
  return counts;
}

/**
 * Degradation summary for the export preview: only the entries
 * that actually lose something, worst first
 * (unsupported > unknown > partial).
 */
export function degradationSummary(degradations) {
  const rank = { unsupported: 0, unknown: 1, partial: 2, supported: 3 };
  return [...(degradations ?? [])]
    .filter((d) => d.support !== "supported")
    .sort((a, b) => (rank[a.support] ?? 1) - (rank[b.support] ?? 1));
}

/** Targets that can really zoom live windows (canvas compositors). */
export function zoomCapableTargets(matrix) {
  return (matrix ?? [])
    .filter((t) => cellFor(t, "canvas.zoom").support === "supported")
    .map((t) => t.id);
}
