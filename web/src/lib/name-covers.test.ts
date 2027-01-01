/** Where the covers over a student's name go on the full paper. */
import { expect, it } from 'vitest';
import type { RegionBox } from '@/api/outline';
import { nameCovers } from './name-covers';

const box = (page: number, y: number, height: number): RegionBox => ({
  page,
  bbox: [0.6, y, 0.3, height],
});

it('covers from the top edge to past a box in the top half', () => {
  const [cover, ...others] = nameCovers([box(1, 0.04, 0.06)]);
  expect(others).toEqual([]);
  expect(cover).toMatchObject({ page: 1, top: 0 });
  expect(cover.height).toBeCloseTo(0.15);
});

it('covers from past a box in the bottom half to the bottom edge', () => {
  const [cover] = nameCovers([box(2, 0.9, 0.05)]);
  expect(cover.page).toBe(2);
  expect(cover.top).toBeCloseTo(0.85);
  expect(cover.top + cover.height).toBeCloseTo(1);
});

it('goes by the middle of the box, and never past the page', () => {
  // Its middle is above the page's middle, though it ends below it.
  expect(nameCovers([box(1, 0.1, 0.7)])[0].top).toBe(0);
  expect(nameCovers([box(1, 0, 1)])).toEqual([{ page: 1, top: 0, height: 1 }]);
});

it('keeps the largest cover of each edge of each page', () => {
  const covers = nameCovers([
    box(1, 0.02, 0.03),
    box(1, 0.1, 0.05),
    box(1, 0.02, 0.03),
    box(1, 0.95, 0.03),
    box(3, 0.02, 0.03),
  ]);
  expect(covers.map(({ page, top }) => [page, top === 0])).toEqual([
    [1, true],
    [1, false],
    [3, true],
  ]);
  expect(covers[0].height).toBeCloseTo(0.2);
});

it('has nothing to cover without boxes', () => {
  expect(nameCovers([])).toEqual([]);
});
