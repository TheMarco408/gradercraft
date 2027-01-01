// @vitest-environment happy-dom
/** Tests how many rows of a long list are drawn first, and that all of them
 * follow. */
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { useElementScrollRestoration } from '@tanstack/react-router';
import { expect, it, vi } from 'vitest';
import { useRowsInTwoSteps } from './use-rows-in-two-steps';

vi.mock('@tanstack/react-router', () => ({
  useElementScrollRestoration: vi.fn(),
}));

/** How many of `count` rows each drawing of a new list shows, in order. */
async function drawings(count: number) {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const rows = Array.from({ length: count }, (_, index) => index);
  const drawn: number[] = [];
  function List() {
    drawn.push(useRowsInTwoSteps(rows, 'list').length);
    return null;
  }
  const root = createRoot(document.createElement('div'));
  await act(async () => root.render(<List />));
  await act(async () => root.unmount());
  return drawn;
}

it.each([
  ['a new visit starts with a screenful', 150, undefined, [30, 150]],
  ['a list left at its top starts with a screenful', 150, 0, [30, 150]],
  ['going back to a place further down draws all rows', 150, 4000, [150]],
  ['a short list is whole from the start', 12, undefined, [12, 12]],
])('%s', async (_name, count, scrollY, expected) => {
  vi.mocked(useElementScrollRestoration).mockReturnValue(
    scrollY === undefined ? undefined : { scrollX: 0, scrollY }
  );
  expect(await drawings(count)).toEqual(expected);
});
