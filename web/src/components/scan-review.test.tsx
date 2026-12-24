// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ScanBatch } from '@/api/scans';
import { arrangeScan, reviewScan } from '@/api/scans';
import { ScanReview } from './scan-review';

vi.mock('@/api/scans', () => ({
  analyzeScan: vi.fn(),
  arrangeScan: vi.fn(async (_id: string, batch: ScanBatch) => batch),
  processScan: vi.fn(),
  reviewScan: vi.fn(async (_id: string, batch: ScanBatch) => batch),
  scanPageUrl: (_a: string, _b: string, page: number) => `/page/${page}.png`,
}));
vi.mock('./scan-review-checks', () => ({
  SkipSplitCheck: () => null,
  UncheckedAreasWarning: () => null,
}));

const batch = {
  id: 'b1',
  filename: 'class.pdf',
  sha256: 'x',
  page_count: 5,
  created_at: '2026-12-12',
  status: 'review',
  revision: 3,
  mode: 'printed',
  pages_per_submission: 2,
  groups: [
    { key: 'g1', pages: [1, 2], matched_version: 'A' },
    { key: 'g2', pages: [3, 4, 5], matched_version: 'B' },
  ].map((group) => ({
    key: group.key,
    pages: group.pages.map((number) => ({ number, rotation: 0 })),
    submission_id: null,
    scan_warnings: [],
    error: '',
    assignment_version: null,
    matched_version: group.matched_version,
    student: null,
  })),
  excluded_pages: [],
  findings: [],
  message: '',
  started: false,
  assignment_version: null,
  template_scores: {},
  page_matches: {
    1: { version: 'A', printed_page: 1 },
    2: { version: 'A', printed_page: null },
    3: { version: 'B', printed_page: 1 },
  },
} as unknown as ScanBatch;

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  vi.mocked(reviewScan).mockClear();
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

async function render(
  arranging = false,
  onClose = () => {},
  shown: ScanBatch = batch
) {
  await act(async () =>
    root.render(
      <ScanReview
        arranging={arranging}
        onClose={onClose}
        assignmentId="a1"
        batch={shown}
        versions={['A', 'B']}
        busy={false}
        run={async (action) => {
          await action();
        }}
        apply={() => {}}
      />
    )
  );
}

function page(number: number) {
  return container.querySelector<HTMLElement>(`[data-page="${number}"]`)!;
}

function click(number: number, keys: MouseEventInit = {}) {
  act(() => {
    page(number)
      .querySelector('img')!
      .dispatchEvent(new MouseEvent('click', { bubbles: true, ...keys }));
  });
}

function key(number: number, init: KeyboardEventInit) {
  act(() => {
    page(number).dispatchEvent(
      new KeyboardEvent('keydown', { bubbles: true, ...init })
    );
  });
}

function button(name: string) {
  return [...container.querySelectorAll('button')].find(
    (item) => item.textContent?.trim() === name
  )!;
}

async function saveSplit() {
  await act(async () => button('Save split').click());
  return vi.mocked(reviewScan).mock.calls[0];
}

function numbers(groups: { number: number }[][]) {
  return groups.map((group) => group.map((item) => item.number));
}

it('labels each page with the printed page and version it matched', async () => {
  await render();
  expect(page(1).textContent).toContain('A p.1');
  expect(page(3).textContent).toContain('B p.1');
  expect(page(2).getAttribute('aria-label')).toContain(
    'Version A, page not recognised'
  );
  // A page that was never matched has no label.
  expect(page(4).getAttribute('aria-label')).toBe('Page 4');
});

it('selects a range with Shift-click and makes it a new submission', async () => {
  await render();
  click(2);
  click(3, { shiftKey: true });
  expect(container.textContent).toContain('2 pages selected');
  click(5, { ctrlKey: true });
  expect(container.textContent).toContain('3 pages selected');
  act(() => button('New submission').click());
  const [, , groups] = await saveSplit();
  expect(numbers(groups)).toEqual([[1], [2, 3, 5], [4]]);
});

it('moves pages with the keyboard and leaves the focused page out', async () => {
  await render();
  act(() => page(1).focus());
  key(1, { key: 'ArrowRight' });
  expect(document.activeElement).toBe(page(2));
  // "." on the last page of a submission moves it into the next one.
  key(2, { key: '.', code: 'Period' });
  key(2, { key: 'ArrowRight' });
  key(3, { key: 'ArrowRight' });
  expect(document.activeElement).toBe(page(4));
  key(4, { key: 'Delete' });
  expect(document.activeElement).toBe(page(5));
  const [, , groups, excluded] = await saveSplit();
  expect(numbers(groups)).toEqual([[1], [2, 3, 5]]);
  expect(excluded).toEqual([4]);
});

it('selects with Shift+arrows and rotates the selection with R', async () => {
  await render();
  act(() => page(3).focus());
  key(3, { key: 'Enter' });
  key(3, { key: 'ArrowRight', shiftKey: true });
  expect(container.textContent).toContain('2 pages selected');
  key(4, { key: 'r' });
  key(4, { key: 'Escape' });
  expect(container.textContent).toContain('No pages selected');
  const [, , groups] = await saveSplit();
  expect(groups[1].map((item: { rotation: number }) => item.rotation)).toEqual([
    90, 90, 0,
  ]);
});

it('after processing, moves pages between the same submissions and saves them by key', async () => {
  const onClose = vi.fn();
  await render(true, onClose);
  expect(button('New submission')).toBeUndefined();
  expect(container.querySelector('[aria-label^="Split before"]')).toBeNull();
  expect(button('Save page moves').disabled).toBe(true);
  act(() => page(2).focus());
  key(2, { key: '.', code: 'Period' });
  // Leaving out page 1 would empty submission 1: refused, with a note.
  act(() => page(1).focus());
  key(1, { key: 'Delete' });
  expect(container.textContent).toContain(
    'Each submission keeps at least one page'
  );
  expect(page(1)).not.toBeNull();
  await act(async () => button('Save page moves').click());
  const [, , groups, excluded] = vi.mocked(arrangeScan).mock.calls[0];
  expect(
    groups.map((group) => [group.key, group.pages.map((item) => item.number)])
  ).toEqual([
    ['g1', [1]],
    ['g2', [2, 3, 4, 5]],
  ]);
  expect(excluded).toEqual([]);
  expect(onClose).toHaveBeenCalled();
});

it('lets the pages of a removed submission all move away, and leaves the others at one page', async () => {
  const removed = {
    ...batch,
    status: 'review',
    started: true,
    groups: batch.groups.map((group, index) =>
      index === 0
        ? { ...group, removed_submission: 1 }
        : { ...group, submission_id: 2, removed_submission: null }
    ),
  } as unknown as ScanBatch;
  await render(true, () => {}, removed);
  expect(container.textContent).toContain('Removed from submissions');
  // Page 1 is left out; page 2 goes to the other paper: the removed group is empty and goes.
  act(() => page(1).focus());
  key(1, { key: 'Delete' });
  act(() => page(2).focus());
  key(2, { key: '.', code: 'Period' });
  expect(container.textContent).not.toContain(
    'Each submission keeps at least one page'
  );
  await act(async () => button('Save page moves').click());
  const [, , groups, excluded] = vi.mocked(arrangeScan).mock.calls.at(-1)!;
  expect(
    groups.map((group) => [group.key, group.pages.map((item) => item.number)])
  ).toEqual([['g2', [2, 3, 4, 5]]]);
  expect(excluded).toEqual([1]);
});

it('starts a new paper at a page, says how many papers change, and undoes it', async () => {
  await render(true);
  act(() => page(2).focus());
  key(2, { key: 'p', code: 'KeyP' });
  expect(container.textContent).toContain('2 papers change');
  expect(page(2).closest('[aria-label="Submission 2"]')).not.toBeNull();
  await act(async () => button('Save page moves').click());
  const [, , groups] = vi.mocked(arrangeScan).mock.calls.at(-1)!;
  expect(groups.map((group) => group.pages.map((item) => item.number))).toEqual(
    [[1], [2, 3, 4, 5]]
  );
  vi.mocked(arrangeScan).mockClear();
  await render(true);
  act(() => page(2).focus());
  key(2, { key: 'p', code: 'KeyP' });
  act(() => button('Undo').click());
  expect(container.textContent).not.toContain('papers change');
  expect(page(2).closest('[aria-label="Submission 1"]')).not.toBeNull();
});

it("offers New paper starts here on every page but a paper's first", async () => {
  await render(true);
  const label = (number: number) =>
    page(number).querySelector(
      `[aria-label="New paper starts here at page ${number}"]`
    );
  expect(label(1)).toBeNull();
  expect(label(2)).not.toBeNull();
  expect(label(3)).toBeNull();
  // In the last paper too: the pages before go to the previous paper.
  expect(label(4)).not.toBeNull();
});

const finding = {
  kind: 'turned',
  severity: 'high',
  detail: 'Upside down.',
  pages: [2],
  turn: 180,
  order: [],
  must_check: true,
} as const;

function withFindings(findings: object[]) {
  return { ...batch, findings } as unknown as ScanBatch;
}

function check() {
  return container.querySelector('[aria-label="Scan check"]');
}

it('shows no scan check for a clean scan', async () => {
  await render();
  expect(check()).toBeNull();
});

it('turns a page with Apply, and Undo brings the problem back', async () => {
  await render(false, () => {}, withFindings([finding]));
  expect(check()?.textContent).toContain('Turned, page 2: Upside down.');
  expect(page(2).getAttribute('aria-label')).toContain('flagged: Upside down.');
  act(() => button('Apply').click());
  expect(check()).toBeNull();
  act(() => button('Undo').click());
  expect(check()).not.toBeNull();
  act(() => button('Apply').click());
  const [, , groups] = await saveSplit();
  expect(groups[0][1]).toEqual({ number: 2, rotation: 180 });
});

it('puts a paper in order with Apply only when the order is known', async () => {
  const order = {
    ...finding,
    kind: 'page_order',
    pages: [3, 4, 5],
    turn: null,
  };
  await render(false, () => {}, withFindings([{ ...order, order: [] }]));
  expect(check()).not.toBeNull();
  expect(button('Apply')).toBeUndefined();
  await render(false, () => {}, withFindings([{ ...order, order: [4, 3, 5] }]));
  act(() => button('Apply').click());
  expect(check()).toBeNull();
  const [, , groups] = await saveSplit();
  expect(numbers(groups)).toEqual([
    [1, 2],
    [4, 3, 5],
  ]);
});

it('asks to confirm serious findings only, and lists paper warnings once', async () => {
  const blank = {
    ...finding,
    kind: 'blank',
    severity: 'low',
    detail: 'Nothing is written on it.',
    turn: null,
    must_check: false,
  };
  await render(false, () => {}, withFindings([blank]));
  expect(container.textContent).not.toContain('I reviewed the warnings');

  const short = withFindings([blank]);
  short.groups = short.groups.map((group, index) => ({
    ...group,
    scan_warnings: index ? [] : ['Submission: incomplete scan.'],
  }));
  await render(false, () => {}, short);
  expect(container.textContent).toContain('I reviewed the warnings');
  expect(container.textContent?.split('incomplete scan.')).toHaveLength(2);
  expect(check()?.textContent).toContain('Submission 1: incomplete scan.');
});

it('drops the page count and the blank page once that page is left out', async () => {
  const quiet = { ...finding, turn: null, must_check: false };
  await render(
    false,
    () => {},
    withFindings([
      { ...quiet, kind: 'page_count', pages: [], detail: '5 pages.' },
      { ...quiet, kind: 'blank', pages: [5], detail: 'Nothing on it.' },
    ])
  );
  expect(check()?.textContent).toContain('2 things to look at');
  click(5);
  key(5, { key: 'Delete' });
  expect(check()).toBeNull();
});
