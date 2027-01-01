/**
 * Where the full paper is covered while grading is anonymous, so that a
 * student's name and ID cannot be read on it.
 */
import type { RegionBox } from '@/api/outline';

/** A band across the whole width of a page. `top` and `height` are fractions
 * of the page's height, so the band is right at every zoom. */
export type NameCover = { page: number; top: number; height: number };

/** How far a cover goes past the box. A crooked scan is straightened before
 * its boxes are placed, so on the page itself a box can be a little off. */
const MARGIN = 0.05;

/**
 * The covers for a paper's name and ID boxes. Each one runs from the nearer
 * edge of the page, top or bottom, to a little past the far side of the box:
 * a name box at the very top gives a band across the top of the page. Boxes
 * at the same edge of a page share one cover, the largest.
 */
export function nameCovers(identity: RegionBox[]): NameCover[] {
  const covers = new Map<string, NameCover>();
  for (const { page, bbox } of identity) {
    const [, y, , height] = bbox;
    const atTop = y + height / 2 <= 0.5;
    // Never past the page's own edge.
    const size = Math.min(1, (atTop ? y + height : 1 - y) + MARGIN);
    const key = `${page} ${atTop ? 'top' : 'bottom'}`;
    if (size <= (covers.get(key)?.height ?? 0)) continue;
    covers.set(key, { page, top: atTop ? 0 : 1 - size, height: size });
  }
  return [...covers.values()];
}
