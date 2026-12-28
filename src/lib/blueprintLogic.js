/**
 * Pure blueprint logic for Milestone V: OKLab palette extraction
 * from wallpaper samples with locked colors, blueprint diff for
 * the isolated preview, and apply that preserves user overrides.
 * Mirrors crates/scarlix-core/src/blueprint.rs.
 */

function srgbToLinear(c) {
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
}

function linearToSrgb(c) {
  return c <= 0.0031308 ? c * 12.92 : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
}

export function hexToOklab(hex) {
  if (!/^#[0-9a-fA-F]{6}$/.test(hex ?? "")) return null;
  const channel = (i) => srgbToLinear(parseInt(hex.slice(i, i + 2), 16) / 255);
  const r = channel(1);
  const g = channel(3);
  const b = channel(5);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return {
    l: 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    a: 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    b: 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  };
}

export function oklabToHex(color) {
  const l = color.l + 0.3963377774 * color.a + 0.2158037573 * color.b;
  const m = color.l - 0.1055613458 * color.a - 0.0638541728 * color.b;
  const s = color.l - 0.0894841775 * color.a - 1.291485548 * color.b;
  const [lc, mc, sc] = [l ** 3, m ** 3, s ** 3];
  const rgb = [
    4.0767416621 * lc - 3.3077115913 * mc + 0.2309699292 * sc,
    -1.2684380046 * lc + 2.6097574011 * mc - 0.3413193965 * sc,
    -0.0041960863 * lc - 0.7034186147 * mc + 1.707614701 * sc,
  ];
  const hex = rgb
    .map((c) =>
      Math.round(Math.min(1, Math.max(0, linearToSrgb(Math.min(1, Math.max(0, c))))) * 255)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("");
  return `#${hex}`;
}

export function oklabDistance(a, b) {
  return Math.hypot(a.l - b.l, a.a - b.a, a.b - b.b);
}

/**
 * Deterministic weighted k-means in OKLab seeded by farthest
 * point sampling. Locked colors come first, unchanged.
 * samples: [{hex, weight}], locks: [{role, hex}].
 */
export function paletteFromSamples(samples, locks, count) {
  if (!samples?.length || count < 1) return { error: "bad-input" };
  const points = [];
  for (const sample of samples) {
    const color = hexToOklab(sample.hex);
    if (!color || !(sample.weight > 0)) return { error: "bad-sample" };
    points.push({ color, weight: sample.weight });
  }
  const result = [...(locks ?? [])];
  const wanted = count - result.length;
  if (wanted <= 0) return { palette: result };

  const lockPoints = result.map((lock) => hexToOklab(lock.hex)).filter(Boolean);
  const centers = [
    points.reduce((best, p) => (p.weight > best.weight ? p : best), points[0]).color,
  ];
  while (centers.length < Math.min(wanted, points.length)) {
    let best = null;
    for (const point of points) {
      const nearest = Math.min(
        ...centers.concat(lockPoints).map((c) => oklabDistance(point.color, c)),
      );
      const score = nearest * Math.sqrt(point.weight);
      if (!best || score > best.score) best = { color: point.color, score };
    }
    if (!best || best.score <= 1e-9) break;
    centers.push(best.color);
  }
  for (let iteration = 0; iteration < 32; iteration += 1) {
    const sums = centers.map(() => ({ l: 0, a: 0, b: 0, w: 0 }));
    for (const point of points) {
      let nearest = 0;
      let nearestDistance = Infinity;
      centers.forEach((center, i) => {
        const distance = oklabDistance(point.color, center);
        if (distance < nearestDistance) {
          nearestDistance = distance;
          nearest = i;
        }
      });
      const sum = sums[nearest];
      sum.l += point.color.l * point.weight;
      sum.a += point.color.a * point.weight;
      sum.b += point.color.b * point.weight;
      sum.w += point.weight;
    }
    sums.forEach((sum, i) => {
      if (sum.w > 0) {
        centers[i] = { l: sum.l / sum.w, a: sum.a / sum.w, b: sum.b / sum.w };
      }
    });
  }
  centers.sort((a, b) => a.l - b.l);
  centers.forEach((center, i) => {
    result.push({ role: `color${i + 1}`, hex: oklabToHex(center) });
  });
  return { palette: result };
}

/** Isolated preview diff; override roles are marked protected. */
export function blueprintDiff(currentPalette, blueprint, overrides) {
  const changes = [];
  for (const color of blueprint.palette ?? []) {
    const from = (currentPalette ?? []).find((c) => c.role === color.role)?.hex ?? "";
    if (from !== color.hex) {
      changes.push({
        field: `palette.${color.role}`,
        from,
        to: color.hex,
        protected: (overrides ?? []).includes(color.role),
      });
    }
  }
  return changes;
}

/** Apply a blueprint preserving every override role exactly. */
export function applyBlueprint(currentPalette, blueprint, overrides) {
  const palette = structuredClone(currentPalette ?? []);
  for (const color of blueprint.palette ?? []) {
    if ((overrides ?? []).includes(color.role)) continue;
    const existing = palette.find((c) => c.role === color.role);
    if (existing) Object.assign(existing, structuredClone(color));
    else palette.push(structuredClone(color));
  }
  return palette;
}

/** Reject blueprints carrying URLs, paths or shell characters. */
export function blueprintActiveContent(blueprint) {
  const fields = [blueprint?.name, blueprint?.author, blueprint?.credits, blueprint?.wallpaperName];
  return fields.some(
    (value) =>
      typeof value === "string" &&
      (value.toLowerCase().includes("://") ||
        value.toLowerCase().includes("javascript:") ||
        /[/\\;`$]/.test(value) ||
        value.includes("..")),
  );
}
