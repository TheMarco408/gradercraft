/**
 * Lets a long list appear before all of it is built. Building a row of the
 * class lists takes a few milliseconds, so a class of 150 kept the page empty
 * for most of a second.
 */
import { startTransition, useEffect, useState } from 'react';
import { useElementScrollRestoration } from '@tanstack/react-router';

/** More rows than a tall window shows. */
const FIRST_ROWS = 30;

/**
 * The rows to draw now: the first screenful when the list opens, and all of
 * them right after that is on screen. The rest is added as a React transition,
 * which gives way to typing and clicking while it is built.
 *
 * `scrollId` is the `scrollId` of the table that shows the rows. When the
 * router has a scroll position to go back to, all rows are drawn at once: it
 * scrolls as soon as the page is there, and 30 rows may be too short for that.
 */
export function useRowsInTwoSteps<Row>(rows: Row[], scrollId: string): Row[] {
  const saved = useElementScrollRestoration({
    id: scrollId,
    // The same key as the router's own `getScrollRestorationKey`.
    getKey: (location) => location.pathname,
  });
  const [whole, setWhole] = useState((saved?.scrollY ?? 0) > 0);
  useEffect(() => {
    startTransition(() => setWhole(true));
  }, []);
  return whole ? rows : rows.slice(0, FIRST_ROWS);
}
