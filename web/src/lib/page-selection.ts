import type { ScanBatch, ScanPage } from '@/api/scans';
import { nonempty, type PageGroup } from './scan-groups';

/** Every page number in the order the organizer shows them. */
export function displayOrder(groups: PageGroup[]): number[] {
  return groups.flatMap((group) => group.pages.map((page) => page.number));
}

/** The pages from `anchor` to `target` inclusive, in display order (Shift-click). */
export function selectRange(
  groups: PageGroup[],
  anchor: number,
  target: number
): Set<number> {
  const order = displayOrder(groups);
  const from = order.indexOf(anchor);
  const to = order.indexOf(target);
  if (from === -1 || to === -1) return new Set([target]);
  return new Set(order.slice(Math.min(from, to), Math.max(from, to) + 1));
}

/** Adds or removes one page (Ctrl/⌘-click). */
export function toggle(selected: ReadonlySet<number>, number: number) {
  const next = new Set(selected);
  if (!next.delete(number)) next.add(number);
  return next;
}

function take(groups: PageGroup[], numbers: ReadonlySet<number>) {
  const taken: ScanPage[] = [];
  const rest = groups.map((group) => ({
    ...group,
    pages: group.pages.filter((page) => {
      if (!numbers.has(page.number)) return true;
      taken.push(page);
      return false;
    }),
  }));
  return { taken, rest };
}

/**
 * Moves the selected pages, in display order, to the end of the group that
 * is `groupIndex` before the move (`groups.length` starts a new student).
 * Groups left empty are removed.
 */
export function moveSelection(
  groups: PageGroup[],
  numbers: ReadonlySet<number>,
  groupIndex: number
): PageGroup[] {
  const { taken, rest } = take(groups, numbers);
  if (!taken.length) return groups;
  if (groupIndex >= rest.length)
    rest.push({ id: crypto.randomUUID(), pages: taken, version: null });
  else
    rest[groupIndex] = {
      ...rest[groupIndex],
      pages: [...rest[groupIndex].pages, ...taken],
    };
  return nonempty(rest);
}

/** The selected pages become a new student, placed after the first one's group. */
export function newStudentFromSelection(
  groups: PageGroup[],
  numbers: ReadonlySet<number>
): PageGroup[] {
  const first = groups.findIndex((group) =>
    group.pages.some((page) => numbers.has(page.number))
  );
  if (first === -1) return groups;
  const { taken, rest } = take(groups, numbers);
  rest.splice(first + 1, 0, {
    id: crypto.randomUUID(),
    pages: taken,
    version: null,
  });
  return nonempty(rest);
}

/** Leaves the selected pages out of every submission. */
export function excludePages(
  groups: PageGroup[],
  numbers: ReadonlySet<number>
): PageGroup[] {
  return nonempty(take(groups, numbers).rest);
}

/**
 * After a drag of `anchor`, brings the other selected pages beside it, in
 * the order they had before the drag (`order`), so several pages move as one.
 */
export function gatherAround(
  groups: PageGroup[],
  anchor: number,
  order: number[]
): PageGroup[] {
  const others = new Set(order.filter((number) => number !== anchor));
  if (!others.size) return groups;
  const { taken, rest } = take(groups, others);
  const byNumber = new Map(taken.map((page) => [page.number, page]));
  const at = rest.findIndex((group) =>
    group.pages.some((page) => page.number === anchor)
  );
  if (at === -1) return groups;
  const pages = rest[at].pages.flatMap((page) =>
    page.number === anchor
      ? order.flatMap((number) =>
          number === anchor
            ? [page]
            : byNumber.has(number)
              ? [byNumber.get(number)!]
              : []
        )
      : [page]
  );
  rest[at] = { ...rest[at], pages };
  return nonempty(rest);
}

export type Direction = 'left' | 'right' | 'up' | 'down' | 'home' | 'end';

/**
 * The page keyboard focus goes to: left/right step through every page in
 * order; up/down go to the previous/next student at the same position;
 * home/end go to the first/last page of the student.
 */
export function neighbour(
  groups: PageGroup[],
  number: number,
  direction: Direction
): number | null {
  const row = groups.findIndex((group) =>
    group.pages.some((page) => page.number === number)
  );
  if (row === -1) return null;
  const pages = groups[row].pages;
  const column = pages.findIndex((page) => page.number === number);
  if (direction === 'left' || direction === 'right') {
    const order = displayOrder(groups);
    const next = order[order.indexOf(number) + (direction === 'left' ? -1 : 1)];
    return next ?? null;
  }
  if (direction === 'home') return pages[0].number;
  if (direction === 'end') return pages[pages.length - 1].number;
  const other = groups[row + (direction === 'up' ? -1 : 1)];
  if (!other) return null;
  return other.pages[Math.min(column, other.pages.length - 1)].number;
}

/**
 * Moves one page a place earlier or later (the , and . keys). At either end of a
 * student it crosses into the neighbouring student.
 */
export function shiftPage(
  groups: PageGroup[],
  number: number,
  step: -1 | 1
): PageGroup[] {
  const row = groups.findIndex((group) =>
    group.pages.some((page) => page.number === number)
  );
  if (row === -1) return groups;
  const pages = [...groups[row].pages];
  const at = pages.findIndex((page) => page.number === number);
  const [page] = pages.splice(at, 1);
  const next = [...groups];
  // `pages` no longer holds the page: it stays in its student unless it was
  // already first (moving earlier) or last (moving later).
  const inside = step === -1 ? at > 0 : at < pages.length;
  if (inside) {
    pages.splice(at + step, 0, page);
    next[row] = { ...groups[row], pages };
    return next;
  }
  const other = groups[row + step];
  if (!other) return groups;
  next[row] = { ...groups[row], pages };
  next[row + step] = {
    ...other,
    pages: step === 1 ? [page, ...other.pages] : [...other.pages, page],
  };
  return nonempty(next);
}

export type Recut = {
  groups: PageGroup[];
  changed: number;
  /** Where the pages before the chosen page went: the end of the previous
   * paper (an extra page there) or a shorter paper of their own (a page
   * missing from it). */
  before: 'previous' | 'own';
  /** The paper (index) the chosen page now starts. */
  starts: number;
};

/**
 * "New paper starts here": `number` becomes a paper's first page
 * and every paper after it is cut again every `size` pages; the last one
 * takes what is left. Papers before are untouched, and every paper keeps its
 * place and key, so a processed scan handles it as any page move.
 *
 * The pages before `number` in its paper go where they make the nearer-to-
 * usual paper: in a paper of 8 that lacks a page, page 8 is the next
 * student's page 1, so pages 1–7 stay a paper of 7; when a paper has an extra
 * page, page 10 is the next student's page 1, so page 9 joins the previous
 * paper (9 pages) rather than becoming a paper of 1.
 *
 * Null when the page cannot start a paper: it is a paper's first page, a
 * removed paper is involved, or the pages left cannot fill the papers.
 */
export function startPaperAt(
  groups: PageGroup[],
  number: number,
  size: number
): Recut | null {
  const row = groups.findIndex((group) =>
    group.pages.some((page) => page.number === number)
  );
  if (row === -1 || size < 1) return null;
  const at = groups[row].pages.findIndex((page) => page.number === number);
  if (at === 0) return null;
  const head = groups[row].pages.slice(0, at);
  const own = row < groups.length - 1;
  const previous = row > 0 && !groups[row - 1].removed;
  if (!own && !previous) return null;
  const toPrevious =
    previous &&
    (!own ||
      Math.abs(groups[row - 1].pages.length + at - size) < Math.abs(at - size));
  // The paper `number` opens, and the pages it and the later papers share.
  const starts = toPrevious ? row : row + 1;
  if (groups.slice(starts - 1).some((group) => group.removed)) return null;
  const rest = [
    ...groups[row].pages.slice(at),
    ...groups.slice(row + 1).flatMap((group) => group.pages),
  ];
  const later = groups.length - starts;
  if (rest.length < (later - 1) * size + 1) return null;
  const next = groups.map((group, index) => {
    if (index < starts - 1) return group;
    if (index === starts - 1)
      return {
        ...group,
        pages: toPrevious ? [...group.pages, ...head] : head,
      };
    const from = (index - starts) * size;
    return {
      ...group,
      pages: rest.slice(
        from,
        index === groups.length - 1 ? undefined : from + size
      ),
    };
  });
  const signature = (group: PageGroup) =>
    group.pages.map((page) => page.number).join(',');
  const changed = next.filter(
    (group, index) => signature(group) !== signature(groups[index])
  ).length;
  return {
    groups: next,
    changed,
    before: toPrevious ? 'previous' : 'own',
    starts,
  };
}

export type PageMatchLabel = { short: string; long: string; known: boolean };

/** What a scanned page was recognised as, for its corner label. */
export function pageMatchLabel(
  batch: ScanBatch,
  number: number,
  versions: string[]
): PageMatchLabel | null {
  const match = batch.page_matches?.[number];
  if (!match) return null;
  const version = versions.length > 1 && match.version ? match.version : null;
  const prefix = version ? `${version} ` : '';
  const of = version ? ` of Version ${version}` : '';
  if (match.printed_page === null)
    return {
      short: `${prefix}?`,
      long: version
        ? `Version ${version}, page not recognised`
        : 'not recognised',
      known: false,
    };
  return {
    short: `${prefix}p.${match.printed_page}`,
    long: `printed page ${match.printed_page}${of}`,
    known: true,
  };
}
