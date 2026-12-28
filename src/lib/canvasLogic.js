/**
 * Pure canvas logic for the Studio canvas chapter (Milestone S):
 * view transforms, semantic zoom, snapping, bento packing, undo
 * history and the simulated default desktop. No DOM, no backend —
 * the editor drives rendering from these values and the core
 * re-validates anything that gets applied for real.
 */

const MIN_SCALE = 0.1;
const MAX_SCALE = 4;
const DEFAULT_SNAP_THRESHOLD = 8;
const DEFAULT_HISTORY_LIMIT = 50;

function finite(value, fallback) {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function clamp(value, min, max) {
  return Math.min(max, Math.max(min, value));
}

function normalizeView(view) {
  const scale = finite(view?.scale, 1);
  return {
    scale: scale > 0 ? scale : 1,
    tx: finite(view?.tx, 0),
    ty: finite(view?.ty, 0),
  };
}

/** Zoom level band: "overview" below 0.55, "detail" above 1.6. */
export function semanticZoom(scale) {
  const s = finite(scale, 1);
  if (s < 0.55) return "overview";
  if (s > 1.6) return "detail";
  return "normal";
}

/**
 * Zoom by `factor` keeping the world point under `cursor`
 * (screen px) fixed on screen. Scale is clamped to 0.1..4.
 * Returns a new view; the input is never mutated.
 */
export function zoomAt(view, cursor, factor) {
  const current = normalizeView(view);
  const f = finite(factor, 1);
  if (f <= 0) return current;
  const cx = finite(cursor?.x, 0);
  const cy = finite(cursor?.y, 0);
  const scale = clamp(current.scale * f, MIN_SCALE, MAX_SCALE);
  const world = screenToWorld(current, { x: cx, y: cy });
  return {
    scale,
    tx: cx - world.x * scale,
    ty: cy - world.y * scale,
  };
}

/** View that fits the whole plate in the viewport, centred. */
export function fitView(plateW, plateH, viewW, viewH, padding = 0) {
  const pw = finite(plateW, 0);
  const ph = finite(plateH, 0);
  const vw = finite(viewW, 0);
  const vh = finite(viewH, 0);
  if (pw <= 0 || ph <= 0 || vw <= 0 || vh <= 0) {
    return { scale: 1, tx: 0, ty: 0 };
  }
  const pad = Math.max(0, finite(padding, 0));
  const availW = Math.max(1, vw - pad * 2);
  const availH = Math.max(1, vh - pad * 2);
  const scale = Math.min(availW / pw, availH / ph);
  return {
    scale,
    tx: (vw - pw * scale) / 2,
    ty: (vh - ph * scale) / 2,
  };
}

export function screenToWorld(view, point) {
  const v = normalizeView(view);
  return {
    x: (finite(point?.x, 0) - v.tx) / v.scale,
    y: (finite(point?.y, 0) - v.ty) / v.scale,
  };
}

export function worldToScreen(view, point) {
  const v = normalizeView(view);
  return {
    x: finite(point?.x, 0) * v.scale + v.tx,
    y: finite(point?.y, 0) * v.scale + v.ty,
  };
}

/**
 * Snap one coordinate to the nearest guide line or grid multiple
 * within `threshold` (inclusive). Guides win ties over the grid.
 * `guide` is the guide line snapped to, or null for a grid snap
 * or no snap at all.
 */
export function snapValue(value, grid, guides, threshold = DEFAULT_SNAP_THRESHOLD) {
  const v = finite(value, 0);
  const limit = Math.max(0, finite(threshold, DEFAULT_SNAP_THRESHOLD));
  let best = null; // { value, guide, distance }
  for (const guide of guides ?? []) {
    if (typeof guide !== "number" || !Number.isFinite(guide)) continue;
    const distance = Math.abs(guide - v);
    if (distance <= limit && (!best || distance < best.distance)) {
      best = { value: guide, guide, distance };
    }
  }
  const g = finite(grid, 0);
  if (g > 0) {
    const snapped = Math.round(v / g) * g;
    const distance = Math.abs(snapped - v);
    if (distance <= limit && (!best || distance < best.distance)) {
      best = { value: snapped, guide: null, distance };
    }
  }
  return best ? { value: best.value, guide: best.guide } : { value: v, guide: null };
}

/**
 * Best snap delta for one axis: every anchor (start / centre / end
 * of the moving rect) against every guide line from the other
 * rects and against grid multiples. Smallest movement wins;
 * guides win ties over the grid, earlier anchors win further ties.
 */
function snapAxis(start, size, guideLines, grid, threshold) {
  const anchors = [start, start + size / 2, start + size];
  let best = null; // { delta, distance, isGuide }
  const consider = (target, anchor, isGuide) => {
    const delta = target - anchor;
    const distance = Math.abs(delta);
    if (distance > threshold) return;
    if (
      !best ||
      distance < best.distance ||
      (distance === best.distance && isGuide && !best.isGuide)
    ) {
      best = { delta, distance, isGuide };
    }
  };
  for (const anchor of anchors) {
    for (const line of guideLines) consider(line, anchor, true);
  }
  const g = finite(grid, 0);
  if (g > 0) {
    for (const anchor of anchors) {
      consider(Math.round(anchor / g) * g, anchor, false);
    }
  }
  return best ? best.delta : 0;
}

/** Guide lines that end up exactly aligned with a rect anchor. */
function alignedGuides(start, size, guideLines) {
  const anchors = [start, start + size / 2, start + size];
  const aligned = guideLines.filter((line) =>
    anchors.some((anchor) => Math.abs(anchor - line) < 1e-9),
  );
  return [...new Set(aligned)].sort((a, b) => a - b);
}

/**
 * Snap a rect's position (size never changes) so its left / centre /
 * right and top / centre / bottom edges align with the same edges
 * of `others` or with the grid, within `threshold`. Returns a new
 * rect plus the guide lines that ended up aligned per axis; a pure
 * grid snap reports no guides. An entry in `others` with the same
 * id as the rect is ignored (the rect never snaps to itself).
 */
export function snapRect(rect, others, grid, threshold = DEFAULT_SNAP_THRESHOLD) {
  const limit = Math.max(0, finite(threshold, DEFAULT_SNAP_THRESHOLD));
  const width = Math.max(0, finite(rect?.width, 0));
  const height = Math.max(0, finite(rect?.height, 0));
  const x = finite(rect?.x, 0);
  const y = finite(rect?.y, 0);
  const linesX = [];
  const linesY = [];
  for (const other of others ?? []) {
    if (!other) continue;
    if (rect?.id != null && other.id === rect.id) continue;
    const ox = finite(other.x, NaN);
    const oy = finite(other.y, NaN);
    const ow = Math.max(0, finite(other.width, 0));
    const oh = Math.max(0, finite(other.height, 0));
    if (Number.isFinite(ox)) linesX.push(ox, ox + ow / 2, ox + ow);
    if (Number.isFinite(oy)) linesY.push(oy, oy + oh / 2, oy + oh);
  }
  const snappedX = x + snapAxis(x, width, linesX, grid, limit);
  const snappedY = y + snapAxis(y, height, linesY, grid, limit);
  return {
    rect: { ...rect, x: snappedX, y: snappedY, width, height },
    guides: {
      x: alignedGuides(snappedX, width, linesX),
      y: alignedGuides(snappedY, height, linesY),
    },
  };
}

/**
 * Keep a rect fully inside the plate. A rect larger than the plate
 * is pinned to the origin on that axis; its size never changes.
 */
export function clampRectToPlate(rect, plateW, plateH) {
  const width = Math.max(0, finite(rect?.width, 0));
  const height = Math.max(0, finite(rect?.height, 0));
  const maxX = Math.max(0, finite(plateW, 0) - width);
  const maxY = Math.max(0, finite(plateH, 0) - height);
  return {
    ...rect,
    x: clamp(finite(rect?.x, 0), 0, maxX),
    y: clamp(finite(rect?.y, 0), 0, maxY),
    width,
    height,
  };
}

/**
 * Deterministic row ("bento") packing in input order: elements flow
 * left to right and wrap to a new row when they would cross the
 * plate edge; each row is as tall as its tallest element. When the
 * packed result is taller than the plate (or a single element is
 * wider than the plate) everything — positions and sizes — is
 * scaled down uniformly to fit. All other fields are preserved and
 * the input elements are never mutated.
 */
export function bentoPack(elements, plateW, plateH, gap = 16) {
  const list = elements ?? [];
  const pw = finite(plateW, 0);
  const ph = finite(plateH, 0);
  if (list.length === 0) return [];
  if (pw <= 0 || ph <= 0) return list.map((el) => ({ ...el }));
  const g = Math.max(0, finite(gap, 16));

  const placed = [];
  let x = 0;
  let y = 0;
  let rowHeight = 0;
  let maxRowWidth = 0;
  for (const el of list) {
    const width = Math.max(0, finite(el?.width, 0));
    const height = Math.max(0, finite(el?.height, 0));
    if (x > 0 && x + width > pw) {
      y += rowHeight + g;
      x = 0;
      rowHeight = 0;
    }
    placed.push({ ...el, x, y, width, height });
    x += width + g;
    rowHeight = Math.max(rowHeight, height);
    maxRowWidth = Math.max(maxRowWidth, x - g);
  }
  const totalHeight = y + rowHeight;

  let factor = 1;
  if (totalHeight > ph) factor = Math.min(factor, ph / totalHeight);
  if (maxRowWidth > pw) factor = Math.min(factor, pw / maxRowWidth);
  if (factor >= 1) return placed;
  return placed.map((el) => ({
    ...el,
    x: el.x * factor,
    y: el.y * factor,
    width: el.width * factor,
    height: el.height * factor,
  }));
}

function deepCopy(state) {
  if (state === undefined) return undefined;
  try {
    return structuredClone(state);
  } catch {
    return JSON.parse(JSON.stringify(state));
  }
}

/**
 * Undo/redo history over deep-copied snapshots. `push(state)`
 * records a state to return to and clears the redo branch.
 * `undo(current)` hands back the last pushed state and parks
 * `current` for redo; `redo(current)` is the mirror image. Both
 * return null when there is nothing to go to. At most `limit`
 * undo entries are kept, oldest dropped first; a limit of 0
 * disables recording. Stored states are isolated from caller
 * mutation in both directions.
 */
export function createHistory(limit = DEFAULT_HISTORY_LIMIT) {
  const max = Math.max(0, Math.floor(finite(limit, DEFAULT_HISTORY_LIMIT)));
  const undoStack = [];
  const redoStack = [];
  return {
    push(state) {
      if (max === 0) return;
      undoStack.push(deepCopy(state));
      while (undoStack.length > max) undoStack.shift();
      redoStack.length = 0;
    },
    undo(current) {
      if (undoStack.length === 0) return null;
      if (current !== undefined) redoStack.push(deepCopy(current));
      return deepCopy(undoStack.pop());
    },
    redo(current) {
      if (redoStack.length === 0) return null;
      if (current !== undefined) {
        undoStack.push(deepCopy(current));
        while (undoStack.length > max && max > 0) undoStack.shift();
      }
      return deepCopy(redoStack.pop());
    },
    canUndo() {
      return undoStack.length > 0;
    },
    canRedo() {
      return redoStack.length > 0;
    },
  };
}

/**
 * The simulated desktop the canvas starts from, on a 1600x900
 * plate: top bar, two windows, a clock widget, a floating island
 * and a dock. Fresh objects on every call.
 */
export function defaultCanvasElements() {
  return [
    { id: "bar", kind: "bar", label: "Bar", x: 0, y: 0, width: 1600, height: 40, z: 10, locked: true },
    { id: "window-1", kind: "window", label: "Window 1", x: 64, y: 88, width: 680, height: 560, z: 1, locked: false },
    { id: "window-2", kind: "window", label: "Window 2", x: 776, y: 88, width: 520, height: 560, z: 2, locked: false },
    { id: "clock", kind: "widget", label: "Clock", x: 1328, y: 88, width: 208, height: 160, z: 3, locked: false },
    { id: "island", kind: "island", label: "Island", x: 680, y: 52, width: 240, height: 40, z: 20, locked: false },
    { id: "dock", kind: "dock", label: "Dock", x: 520, y: 796, width: 560, height: 72, z: 10, locked: true },
  ];
}
