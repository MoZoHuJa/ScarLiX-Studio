/**
 * Pure Display Deck geometry (Milestone M5), dependency-free so it
 * is unit-testable with `node --test`. Mirrors scarlix-core
 * `display.rs` exactly: logical sizes, collisions and snapping use
 * the same integer arithmetic, so the canvas never disagrees with
 * the core validation. The core re-checks everything on plan.
 */

export function swapsAxes(transform) {
  return ["rotate-90", "rotate-270", "flipped-90", "flipped-270"].includes(
    transform,
  );
}

export function logicalSize(output) {
  const swap = swapsAxes(output.transform);
  const w = swap ? output.mode.height : output.mode.width;
  const h = swap ? output.mode.width : output.mode.height;
  const scale = Math.max(1, output.scaleMilli);
  return {
    width: Math.round((w * 1000) / scale),
    height: Math.round((h * 1000) / scale),
  };
}

export function rect(output) {
  const size = logicalSize(output);
  return {
    x1: output.x,
    y1: output.y,
    x2: output.x + size.width,
    y2: output.y + size.height,
  };
}

/** Overlapping enabled output name pairs (touching edges is fine). */
export function collisions(outputs) {
  const enabled = outputs.filter((o) => o.enabled);
  const out = [];
  for (let i = 0; i < enabled.length; i++) {
    for (let j = i + 1; j < enabled.length; j++) {
      const a = rect(enabled[i]);
      const b = rect(enabled[j]);
      if (a.x1 < b.x2 && b.x1 < a.x2 && a.y1 < b.y2 && b.y1 < a.y2) {
        out.push([enabled[i].name, enabled[j].name]);
      }
    }
  }
  return out;
}

/** Snap a moving output to neighbours' edges within threshold. */
export function snapPosition(moving, x, y, others, threshold = 24) {
  const size = logicalSize(moving);
  let bestX = x;
  let bestDx = threshold + 1;
  let bestY = y;
  let bestDy = threshold + 1;
  for (const other of others) {
    if (!other.enabled || other.name === moving.name) continue;
    const r = rect(other);
    for (const candidate of [r.x2, r.x1 - size.width, r.x1, r.x2 - size.width]) {
      const d = Math.abs(candidate - x);
      if (d < bestDx) {
        bestDx = d;
        bestX = candidate;
      }
    }
    for (const candidate of [r.y2, r.y1 - size.height, r.y1, r.y2 - size.height]) {
      const d = Math.abs(candidate - y);
      if (d < bestDy) {
        bestDy = d;
        bestY = candidate;
      }
    }
  }
  return {
    x: bestDx <= threshold ? bestX : x,
    y: bestDy <= threshold ? bestY : y,
  };
}

/** Fit all outputs into a canvas box, preserving aspect. */
export function fitTransform(outputs, boxWidth, boxHeight, padding = 24) {
  const enabled = outputs.filter((o) => o.enabled);
  const list = enabled.length ? enabled : outputs;
  if (!list.length) return { scale: 1, offsetX: padding, offsetY: padding };
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const output of list) {
    const r = rect(output);
    minX = Math.min(minX, r.x1);
    minY = Math.min(minY, r.y1);
    maxX = Math.max(maxX, r.x2);
    maxY = Math.max(maxY, r.y2);
  }
  const width = Math.max(1, maxX - minX);
  const height = Math.max(1, maxY - minY);
  const scale = Math.min(
    (boxWidth - padding * 2) / width,
    (boxHeight - padding * 2) / height,
  );
  return {
    scale,
    offsetX: padding - minX * scale + (boxWidth - padding * 2 - width * scale) / 2,
    offsetY: padding - minY * scale + (boxHeight - padding * 2 - height * scale) / 2,
  };
}

export function modeLabel(mode) {
  return `${mode.width}x${mode.height}`;
}

export function refreshLabel(mode) {
  return `${(mode.refreshMhz / 1000).toFixed(3)} Hz`;
}
