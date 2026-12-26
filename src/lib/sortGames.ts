import type { Game } from "../types";

/**
 * Sorts games strictly by Most Recently Launched (`lastPlayed` ISO timestamp descending):
 * - Most recently launched game is ALWAYS 1st,
 * - 2nd most recently launched game is ALWAYS 2nd, etc.
 * - Never-launched games follow cleanly ordered by favorites, playtime, then title.
 */
export function sortGamesByMostRecentlyLaunched(games: Game[]): Game[] {
  return [...games].sort((a, b) => {
    const ta = a.lastPlayed ? Date.parse(a.lastPlayed) : 0;
    const tb = b.lastPlayed ? Date.parse(b.lastPlayed) : 0;
    const validA = Number.isFinite(ta) && ta > 0 ? ta : 0;
    const validB = Number.isFinite(tb) && tb > 0 ? tb : 0;
    if (validA !== validB) return validB - validA;
    if (a.favorite !== b.favorite) return a.favorite ? -1 : 1;
    if (a.playtimeMinutes !== b.playtimeMinutes) {
      return b.playtimeMinutes - a.playtimeMinutes;
    }
    return a.title.localeCompare(b.title);
  });
}
