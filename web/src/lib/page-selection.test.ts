import { expect, it } from 'vitest';
import type { PageGroup } from './scan-groups';
import {
  excludePages,
  gatherAround,
  moveSelection,
  neighbour,
  newStudentFromSelection,
  selectRange,
  shiftPage,
  startPaperAt,
  toggle,
} from './page-selection';

function groups(...numbers: number[][]): PageGroup[] {
  return numbers.map((pages, index) => ({
    id: `g${index}`,
    pages: pages.map((number) => ({ number, rotation: 0 as const })),
    version: null,
  }));
}

function numbers(result: PageGroup[]) {
  return result.map((group) => group.pages.map((page) => page.number));
}

it('selects a range in display order across students', () => {
  const plan = groups([1, 2], [5, 3], [4]);
  expect([...selectRange(plan, 2, 3)]).toEqual([2, 5, 3]);
  expect([...selectRange(plan, 4, 5)]).toEqual([5, 3, 4]);
  expect([...selectRange(plan, 9, 1)]).toEqual([1]);
});

it('toggles one page', () => {
  expect([...toggle(new Set([1, 2]), 2)]).toEqual([1]);
  expect([...toggle(new Set([1]), 3)]).toEqual([1, 3]);
});

it('moves a selection to another student or a new one', () => {
  const plan = groups([1, 2, 3], [4, 5]);
  expect(numbers(moveSelection(plan, new Set([3, 1]), 1))).toEqual([
    [2],
    [4, 5, 1, 3],
  ]);
  expect(numbers(moveSelection(plan, new Set([4, 5]), 0))).toEqual([
    [1, 2, 3, 4, 5],
  ]);
  expect(numbers(moveSelection(plan, new Set([2]), 2))).toEqual([
    [1, 3],
    [4, 5],
    [2],
  ]);
  expect(moveSelection(plan, new Set([9]), 0)).toBe(plan);
});

it('makes a new student from a selection after the first one', () => {
  const plan = groups([1, 2, 3], [4, 5], [6]);
  expect(numbers(newStudentFromSelection(plan, new Set([2, 5])))).toEqual([
    [1, 3],
    [2, 5],
    [4],
    [6],
  ]);
  expect(numbers(newStudentFromSelection(plan, new Set([4, 5])))).toEqual([
    [1, 2, 3],
    [4, 5],
    [6],
  ]);
});

it('leaves selected pages out', () => {
  expect(numbers(excludePages(groups([1, 2], [3]), new Set([3, 1])))).toEqual([
    [2],
  ]);
});

it('gathers a dragged selection beside the dragged page', () => {
  // Page 2 was dragged into the second student; 1 and 3 follow it.
  const after = groups([1, 3], [4, 2, 5]);
  expect(numbers(gatherAround(after, 2, [1, 2, 3]))).toEqual([[4, 1, 2, 3, 5]]);
  expect(numbers(gatherAround(after, 2, [2]))).toEqual([
    [1, 3],
    [4, 2, 5],
  ]);
});

it('finds the keyboard neighbour of a page', () => {
  const plan = groups([1, 2, 3], [4], [5, 6]);
  expect(neighbour(plan, 3, 'right')).toBe(4);
  expect(neighbour(plan, 4, 'left')).toBe(3);
  expect(neighbour(plan, 1, 'left')).toBeNull();
  expect(neighbour(plan, 3, 'down')).toBe(4);
  expect(neighbour(plan, 4, 'down')).toBe(5);
  expect(neighbour(plan, 6, 'up')).toBe(4);
  expect(neighbour(plan, 1, 'up')).toBeNull();
  expect(neighbour(plan, 2, 'end')).toBe(3);
  expect(neighbour(plan, 6, 'home')).toBe(5);
});

it('moves one page a place, crossing into the next student at the ends', () => {
  const plan = groups([1, 2], [3]);
  expect(numbers(shiftPage(plan, 1, 1))).toEqual([[2, 1], [3]]);
  expect(numbers(shiftPage(plan, 2, 1))).toEqual([[1], [2, 3]]);
  expect(numbers(shiftPage(plan, 3, -1))).toEqual([[1, 2, 3]]);
  expect(numbers(shiftPage(plan, 1, -1))).toEqual([[1, 2], [3]]);
  expect(shiftPage(plan, 3, 1)).toBe(plan);
});

const sample = () =>
  groups(
    [1, 2, 3, 4, 5, 6, 7, 8],
    [9, 10, 11, 12, 13, 14, 15, 16],
    [17, 18, 19, 20, 21, 22, 23, 24],
    [25, 26, 27, 28, 29, 30, 31, 32],
    [33, 34, 35, 36, 37, 38, 39]
  );

it('re-cuts the later papers when a new paper starts at page 8 of 8/8/8/8/7', () => {
  const result = startPaperAt(sample(), 8, 8)!;
  expect(numbers(result.groups).map((pages) => pages.length)).toEqual([
    7, 8, 8, 8, 8,
  ]);
  expect(numbers(result.groups)[1][0]).toBe(8);
  expect(numbers(result.groups)[4]).toEqual([32, 33, 34, 35, 36, 37, 38, 39]);
  expect(result.changed).toBe(5);
  expect(result.groups.map((group) => group.id)).toEqual(
    sample().map((group) => group.id)
  );
});

it('leaves earlier papers alone and lets the last paper take what is left', () => {
  // Page 23 is 6 pages into paper 3: those 6 stay a paper of their own.
  const result = startPaperAt(sample(), 23, 8)!;
  expect(numbers(result.groups).map((pages) => pages.length)).toEqual([
    8, 8, 6, 8, 9,
  ]);
  expect(result.groups.slice(0, 2)).toEqual(sample().slice(0, 2));
  expect(result.changed).toBe(3);
  expect(result.before).toBe('own');
  expect(result.starts).toBe(3);
});

it('gives an extra page to the previous paper rather than making a paper of 1', () => {
  // Paper 1 really has 9 pages: page 10 is the second student's page 1.
  const extra = groups(
    [1, 2, 3, 4, 5, 6, 7, 8],
    [9, 10, 11, 12, 13, 14, 15, 16],
    [17, 18, 19, 20, 21, 22, 23, 24],
    [25, 26, 27, 28, 29, 30, 31, 32],
    [33, 34, 35, 36, 37, 38, 39, 40]
  );
  const result = startPaperAt(extra, 10, 8)!;
  expect(numbers(result.groups).map((pages) => pages.length)).toEqual([
    9, 8, 8, 8, 7,
  ]);
  expect(numbers(result.groups)[1][0]).toBe(10);
  expect(result.before).toBe('previous');
  expect(result.starts).toBe(1);
});

it('starts a new paper from the first paper too, and refuses what cannot work', () => {
  expect(startPaperAt(sample(), 2, 8)).not.toBeNull();
  expect(startPaperAt(sample(), 9, 8)).toBeNull(); // a paper's first page
  // In the last paper, the pages before go to the previous paper.
  expect(
    numbers(startPaperAt(sample(), 36, 8)!.groups).map((pages) => pages.length)
  ).toEqual([8, 8, 8, 11, 4]);
  // Too few pages left to fill the papers after it.
  expect(startPaperAt(groups([1, 2, 3], [4], [5]), 3, 3)).toBeNull();
  expect(startPaperAt(sample(), 99, 8)).toBeNull();
});
