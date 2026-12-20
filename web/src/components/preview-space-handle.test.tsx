// @vitest-environment happy-dom
import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { PreviewEditOverlay } from './preview-edit-overlay';
import { editAssignmentDraft, type QAPreview } from '@/api/queries';

vi.mock('@/api/queries', () => ({ editAssignmentDraft: vi.fn() }));
vi.mock('@/api/question-images', () => ({
  uploadQuestionImage: vi.fn(),
  questionImageUrl: () => null,
}));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children: ReactNode }) => <a href="/">{children}</a>,
}));

const LINE = 22 / 792;
const box = (y: number, height = 0.2) => ({
  page: 1,
  x: 0.1,
  y,
  width: 0.8,
  height,
});
const layout = {
  pages: 1,
  page_size: [612, 792] as [number, number],
  line_height: LINE,
  header: box(0.02, 0.1),
  questions: [
    {
      id: 'q1',
      box: box(0.2),
      text_box: box(0.2, 0.03),
      space_box: box(0.24, 4 * LINE),
      space_lines: 4,
      space: 4,
      parts: [],
    },
    {
      id: 'q2',
      box: box(0.5),
      text_box: box(0.5, 0.03),
      space_box: null,
      parts: [
        {
          id: 'q2a',
          box: box(0.55, 0.1),
          text_box: box(0.55, 0.02),
          space_box: box(0.57, 2.6 * LINE),
          space_lines: 2.6,
          space: null,
        },
      ],
    },
  ],
};
const preview = {
  document: {
    title: 'Quiz',
    instructions: '',
    versions: [],
    questions: [
      {
        id: 'q1',
        prompt: 'One',
        points: 5,
        source_line: 4,
        space: 4,
        new_page: false,
        correct_choice_labels: [],
        outcomes: [],
      },
      {
        id: 'q2',
        prompt: 'Two',
        points: 5,
        source_line: 9,
        new_page: false,
        correct_choice_labels: [],
        outcomes: [],
        subquestions: [
          {
            id: 'q2a',
            prompt: 'Part',
            points: 5,
            source_line: 10,
            new_page: false,
            correct_choice_labels: [],
            outcomes: [],
          },
        ],
      },
    ],
  },
  warnings: [],
  notes: [],
} as unknown as QAPreview;

let root: Root;
let container: HTMLDivElement;
const onSourceChange = vi.fn();

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  onSourceChange.mockReset();
  vi.mocked(editAssignmentDraft).mockReset();
  vi.mocked(editAssignmentDraft).mockResolvedValue({
    qa_markdown: 'NEW SOURCE',
    preview: null,
    validation_error: null,
  });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

async function render() {
  await act(async () =>
    root.render(
      <PreviewEditOverlay
        page={1}
        layout={layout}
        preview={preview}
        version="A"
        source="SOURCE"
        onSourceChange={onSourceChange}
      />
    )
  );
}
const byLabel = (label: string) =>
  document.querySelector<HTMLElement>(`[aria-label="${label}"]`)!;
const settle = () =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
function sentEdit() {
  const [, edits] = vi.mocked(editAssignmentDraft).mock.lastCall!;
  return edits[0];
}
function key(element: HTMLElement, name: string) {
  element.dispatchEvent(
    new KeyboardEvent('keydown', { key: name, bubbles: true })
  );
}

it('puts a handle on each writing space at its bottom edge', async () => {
  await render();
  const first = byLabel('Question 1 answer space');
  expect(first.getAttribute('role')).toBe('slider');
  expect(first.getAttribute('aria-valuenow')).toBe('4');
  expect(parseFloat(first.style.top)).toBeCloseTo((0.24 + 4 * LINE) * 100, 3);
  expect(
    byLabel('Question 2 part a answer space').getAttribute('aria-valuenow')
  ).toBe('3');
  expect(byLabel('Question 2 answer space')).toBeNull();
});

it('the arrow keys and Enter set the space in lines', async () => {
  await render();
  const handle = byLabel('Question 1 answer space');
  await act(async () => {
    key(handle, 'ArrowDown');
    key(handle, 'ArrowDown');
  });
  expect(handle.getAttribute('aria-valuenow')).toBe('6');
  expect(editAssignmentDraft).not.toHaveBeenCalled();
  await act(async () => key(handle, 'Enter'));
  await settle();
  expect(sentEdit()).toMatchObject({ source_line: 4, space: 6 });
  expect(onSourceChange).toHaveBeenCalledWith('NEW SOURCE');
});

it('Escape puts the handle back without saving', async () => {
  await render();
  const handle = byLabel('Question 1 answer space');
  await act(async () => key(handle, 'ArrowUp'));
  await act(async () => key(handle, 'Escape'));
  expect(handle.getAttribute('aria-valuenow')).toBe('4');
  expect(editAssignmentDraft).not.toHaveBeenCalled();
});

it('dragging snaps to whole lines and saves when let go', async () => {
  await render();
  const handle = byLabel('Question 1 answer space');
  handle.parentElement!.getBoundingClientRect = () =>
    ({ height: 792 }) as DOMRect;
  const pointer = (type: string, clientY: number) =>
    handle.dispatchEvent(
      new PointerEvent(type, { clientY, bubbles: true, pointerId: 1 })
    );
  await act(async () => pointer('pointerdown', 300));
  await act(async () => pointer('pointermove', 300 + 2.6 * 22));
  expect(document.body.textContent).toContain('7 lines');
  await act(async () => pointer('pointerup', 300 + 2.6 * 22));
  await settle();
  expect(sentEdit()).toMatchObject({ source_line: 4, space: 7 });
});

it('saving a shared part space at its current size fixes it in lines', async () => {
  await render();
  const handle = byLabel('Question 2 part a answer space');
  await act(async () => key(handle, 'ArrowDown'));
  await act(async () => key(handle, 'ArrowUp'));
  await act(async () => key(handle, 'Enter'));
  await settle();
  expect(sentEdit()).toMatchObject({ source_line: 10, space: 3 });
});

it('the question panel sets the rest of the page and a new page', async () => {
  await render();
  await act(async () => byLabel('Edit question 1').click());
  await settle();
  const rest = document.querySelector<HTMLInputElement>(
    'input[type="radio"][value="rest"]'
  )!;
  await act(async () => rest.click());
  const newPage = [...document.querySelectorAll('label')]
    .find((label) => label.textContent === 'Start on a new page')!
    .querySelector<HTMLInputElement>('input[type="checkbox"]')!;
  await act(async () => newPage.click());
  const save = [...document.querySelectorAll('button')].find(
    (button) => button.textContent === 'Save'
  )!;
  await act(async () => save.click());
  await settle();
  expect(sentEdit()).toMatchObject({
    source_line: 4,
    space: 'rest',
    new_page: true,
  });
});

it('a part offers lines only', async () => {
  await render();
  await act(async () => byLabel('Edit question 2 part a').click());
  await settle();
  expect(
    document.querySelector('input[type="radio"][value="rest"]')
  ).toBeNull();
  expect(document.body.textContent).not.toContain('Start on a new page');
  expect(
    document.querySelector('input[type="radio"][value="lines"]')
  ).not.toBeNull();
});

it('has no drag handles on a scanned assignment', async () => {
  const { LayoutLock, LAYOUT_LOCKED } = await import('@/lib/layout-lock');
  await act(async () =>
    root.render(
      <LayoutLock.Provider value={LAYOUT_LOCKED}>
        <PreviewEditOverlay
          page={1}
          layout={layout}
          preview={preview}
          version="A"
          source="SOURCE"
          onSourceChange={onSourceChange}
        />
      </LayoutLock.Provider>
    )
  );
  expect(
    document.querySelector('[aria-label="Question 1 answer space"]')
  ).toBeNull();
});
