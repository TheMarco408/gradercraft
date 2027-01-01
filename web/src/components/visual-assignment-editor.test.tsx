// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { QAPreview, QuestionEdit } from '@/api/queries';

const draft = vi.hoisted(() => vi.fn());
vi.mock('@/api/queries', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/api/queries')>()),
  editAssignmentDraft: draft,
}));
vi.mock('@/hooks/use-course-points', () => ({
  useCoursePoints: () => ({ points: undefined }),
}));

const { VisualAssignmentEditor } = await import('./visual-assignment-editor');

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.useFakeTimers();
  draft.mockReset();
  draft.mockResolvedValue({ qa_markdown: '', preview: null });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const question = (
  line: number,
  prompt: string,
  extra: Partial<QAPreview['document']['questions'][number]> = {}
) => ({
  id: `q${line}`,
  source_line: line,
  prompt,
  points: 4,
  answers: [],
  rubric: [],
  correct_choice_labels: [],
  outcomes: [],
  new_page: false,
  ...extra,
});

function preview(questions: QAPreview['document']['questions']): QAPreview {
  return {
    document: { title: 'Quiz', questions } as QAPreview['document'],
    warnings: [],
    notes: [],
  };
}

function render(questions: QAPreview['document']['questions']) {
  act(() =>
    root.render(
      <VisualAssignmentEditor
        source="- (4 points) Solve"
        preview={preview(questions)}
        disabled={false}
        structureLocked={false}
        onOutlineChange={() => {}}
        onActiveChange={() => {}}
        onPending={() => {}}
        onResult={() => {}}
        onFailure={() => {}}
      />
    )
  );
}

const button = (name: string) =>
  [...container.querySelectorAll('button')].find(
    (element) => element.textContent?.trim() === name
  );
const labels = () =>
  [...container.querySelectorAll('section[aria-label]')].map((section) =>
    section.getAttribute('aria-label')
  );

/** The edits the editor sends for its next preview. */
async function sentEdits(): Promise<QuestionEdit[]> {
  await act(async () => vi.advanceTimersByTime(400));
  return draft.mock.lastCall![1];
}

it('Add parts moves the answer to part a and adds an empty part b', async () => {
  render([question(1, 'Solve x + 1 = 2.', { answers: ['1'], space: 6 })]);

  act(() => button('Add parts (1a, 1b)')!.click());

  expect(labels()).toEqual(['Question 1', 'Question 1a', 'Question 1b']);
  const edits = await sentEdits();
  const parent = edits.find((edit) => edit.source_line === 1)!;
  const [first, second] = edits.filter((edit) => edit.parent_source_line === 1);
  expect(parent).toMatchObject({
    prompt: 'Solve x + 1 = 2.',
    answers: [],
    rubric: [],
    space: 'auto',
  });
  expect(first).toMatchObject({
    prompt: '',
    points: 4,
    answers: ['1'],
    space: 6,
    from_parent: true,
  });
  expect(second).toMatchObject({ prompt: '', answers: [], from_parent: false });
  expect(parent.points).toBe(first.points + second.points);
  expect(container.textContent).toContain(
    'Question 1 now has parts 1a and 1b; its answer moved to 1a.'
  );
});

it('Undo after Add parts puts the question back', async () => {
  render([question(1, 'Solve', { answers: ['1'] })]);
  act(() => button('Add parts (1a, 1b)')!.click());

  act(() => button('Undo')!.click());

  expect(labels()).toEqual(['Question 1']);
  const edits = await sentEdits();
  expect(edits.find((edit) => edit.source_line === 1)).toMatchObject({
    answers: ['1'],
    points: 4,
  });
  expect(
    edits
      .filter((edit) => edit.parent_source_line === 1)
      .every((edit) => edit.remove)
  ).toBe(true);
});

it('Add part adds the next letter under a question with parts', async () => {
  const part = (line: number, prompt: string) => ({
    ...question(line, prompt),
    id: `q1${prompt}`,
    points: 1,
  });
  render([
    question(1, 'Name primes', { subquestions: [part(2, 'a'), part(3, 'b')] }),
  ]);
  expect(button('Add parts (1a, 1b)')).toBeUndefined();

  act(() => button('Add part 1c')!.click());

  expect(labels()).toEqual([
    'Question 1',
    'Question 1a',
    'Question 1b',
    'Question 1c',
  ]);
  const edits = await sentEdits();
  const added = edits.find((edit) => edit.parent_source_line === 1)!;
  expect(added.source_line).toBeLessThan(0);
  expect(edits.find((edit) => edit.source_line === 1)!.points).toBe(
    2 + added.points
  );
});

it('offers no parts on a locked assignment', () => {
  act(() =>
    root.render(
      <VisualAssignmentEditor
        source="- (4 points) Solve"
        preview={preview([question(1, 'Solve')])}
        disabled={false}
        structureLocked
        onOutlineChange={() => {}}
        onActiveChange={() => {}}
        onPending={() => {}}
        onResult={() => {}}
        onFailure={() => {}}
      />
    )
  );

  expect(button('Add parts (1a, 1b)')).toBeUndefined();
});

it('sends page setup only when it differs from the saved key', async () => {
  act(() =>
    root.render(
      <VisualAssignmentEditor
        source="- (4 points) Solve"
        preview={preview([question(1, 'Solve')])}
        disabled={false}
        structureLocked={false}
        setupOpen
        onOutlineChange={() => {}}
        onActiveChange={() => {}}
        onPending={() => {}}
        onResult={() => {}}
        onFailure={() => {}}
      />
    )
  );
  const pages = container.querySelector<HTMLInputElement>(
    'input[type="number"][id$="-pages"]'
  )!;
  act(() => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value'
    )!.set!.call(pages, '2');
    pages.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await act(async () => vi.advanceTimersByTimeAsync(2000));
  const metadata = draft.mock.lastCall![2];
  expect(metadata).toMatchObject({ blank_pages: 2, title: 'Quiz' });
  for (const field of [
    'show_date',
    'show_time_limit',
    'name_position',
    'cover_page',
    'heading',
    'heading_image',
    'subtitle',
    'page_numbers',
    'footer',
    'instructions_image',
    'formula_sheet',
  ])
    expect(metadata).not.toHaveProperty(field);
});

it('adds the picture right below the Instructions box, outside its label', () => {
  render([question(1, 'Solve')]);

  const add = button('Add picture')!;
  const instructions = [...container.querySelectorAll('label')].find(
    (label) => label.textContent?.trim() === 'Instructions'
  )!;
  // A label names one control: the box, not the picture button as well.
  expect(instructions.querySelectorAll('button, input')).toHaveLength(0);
  expect(instructions.parentElement!.contains(add)).toBe(true);
  expect(add.closest('section')).toBeNull();
});

it('sends the subtitle, footer and page numbers once they are set', async () => {
  render([question(1, 'Solve')]);
  const type = (field: HTMLInputElement | HTMLTextAreaElement, text: string) =>
    act(() => {
      Object.getOwnPropertyDescriptor(
        Object.getPrototypeOf(field),
        'value'
      )!.set!.call(field, text);
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });

  type(
    container.querySelector<HTMLTextAreaElement>('[id$="-subtitle"]')!,
    'Chapters 1 to 3'
  );
  type(
    container.querySelector<HTMLInputElement>('[aria-label="Footer text"]')!,
    'No calculators'
  );
  act(() => button('Page 3 of 5')!.click());
  await act(async () => vi.advanceTimersByTimeAsync(2000));

  expect(draft.mock.lastCall![2]).toMatchObject({
    subtitle: 'Chapters 1 to 3',
    footer: 'No calculators',
    page_numbers: 'page_of',
  });
});

it('sends where the name goes and the cover page once they are chosen', async () => {
  render([question(1, 'Solve')]);
  const cover = container.querySelector<HTMLElement>(
    '[aria-label="Cover page"]'
  )!;

  act(() => button('Top left')!.click());
  act(() => cover.click());
  await act(async () => vi.advanceTimersByTimeAsync(2000));

  expect(draft.mock.lastCall![2]).toMatchObject({
    name_position: 'left',
    cover_page: true,
  });
});
