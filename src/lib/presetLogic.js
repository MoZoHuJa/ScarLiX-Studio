/**
 * Pure UI logic for the preset gallery (Milestone Q): filtering
 * cards by query, hue family and darkness. The backend validates
 * every preset; this only drives what the gallery shows.
 */

export const HUE_FAMILIES = [
  "red",
  "orange",
  "yellow",
  "green",
  "cyan",
  "blue",
  "violet",
  "pink",
  "neutral",
];

/**
 * @param {Array<object>} cards preset cards from the backend
 * @param {{query?: string, hueFamily?: string|null, darkOnly?: boolean|null, validOnly?: boolean}} filter
 */
export function filterPresetCards(cards, filter = {}) {
  const query = String(filter.query ?? "").trim().toLowerCase();
  return cards.filter((card) => {
    if (filter.validOnly && !card.valid) return false;
    if (filter.hueFamily && card.hueFamily !== filter.hueFamily) return false;
    if (filter.darkOnly === true && card.meta?.isDark !== true) return false;
    if (filter.darkOnly === false && card.meta?.isDark !== false) return false;
    if (!query) return true;
    const haystack = [
      card.meta?.name,
      card.meta?.id,
      card.meta?.author,
      card.meta?.description,
      card.meta?.license,
      card.barPosition,
      card.barForm,
    ]
      .filter(Boolean)
      .join(" ")
      .toLowerCase();
    return haystack.includes(query);
  });
}

/** Slug-ish preset id suggestion from a display name. */
export function suggestPresetId(name) {
  const slug = String(name ?? "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slug ? `org.example.${slug}` : "org.example.my-rice";
}
