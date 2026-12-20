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
  Link: ({ children }: { children: ReactNode }) => (
    <a href="/settings/styles/s1">{children}</a>
  ),
}));

const box = (y: number) => ({ page: 1, x: 0.1, y, width: 0.8, height: 0.1 });
const layout = {
  pages: 1,
  page_size: [612, 792] as [number, number],
  line_height: 22 / 792,
  header: box(0.05),
  questions: [
    { id: 'q1', box: box(0.2), text_box: box(0.2), parts: [] },
    {
      id: 'q2',
      box: box(0.4),
      text_box: box(0.4),
      parts: [{ id: 'q2a', box: box(0.45), text_box: box(0.45) }],
    },
  ],
};
const preview = {
  document: {
    title: 'Quiz',
    instructions: 'Be kind.',
    date: '2026-01-01',
    time_limit: '30 min',
    versions: [],
    questions: [
      {
        id: 'q1',
        prompt: 'First **one**',
        points: 5,
        source_line: 4,
        correct_choice_labels: [],
        outcomes: [],
      },
      {
        id: 'q2',
        prompt: 'Second',
        points: 5,
        source_line: 8,
        correct_choice_labels: [],
        outcomes: [],
        subquestions: [
          {
            id: 'q2a',
            prompt: 'Part',
            points: 5,
            source_line: 9,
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

async function render(styleId: string | null = null) {
  await act(async () =>
    root.render(
      <PreviewEditOverlay
        page={1}
        layout={layout}
        preview={preview}
        version="A"
        source="SOURCE"
        styleId={styleId}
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

it('has a hit area for the header, each question and each part', async () => {
  await render();
  for (const label of [
    'Edit header',
    'Edit question 1',
    'Edit question 2',
    'Edit question 2 part a',
  ])
    expect(byLabel(label)).not.toBeNull();
  expect(byLabel('Edit question 2').style.top).toBe('40%');
});

it('opens a question, edits it and saves through the edit route', async () => {
  await render();
  await act(async () => byLabel('Edit question 1').click());
  await settle();
  const field = byLabel('Question 1 text');
  expect(field.querySelector('strong')?.textContent).toBe('one');
  await act(async () => {
    field.innerHTML = 'Changed <b>text</b>';
    field.dispatchEvent(new Event('input', { bubbles: true }));
  });
  const save = [...document.querySelectorAll('button')].find(
    (item) => item.textContent === 'Save'
  )!;
  await act(async () => save.click());
  await settle();
  expect(editAssignmentDraft).toHaveBeenCalledTimes(1);
  const [source, edits, metadata] =
    vi.mocked(editAssignmentDraft).mock.calls[0];
  expect(source).toBe('SOURCE');
  expect(edits).toHaveLength(1);
  expect(edits[0]).toMatchObject({
    source_line: 4,
    prompt: 'Changed **text**',
    points: 5,
  });
  expect(metadata).toMatchObject({ title: 'Quiz', instructions: 'Be kind.' });
  expect(onSourceChange).toHaveBeenCalledWith('NEW SOURCE');
});

it('edits a part by its own line', async () => {
  await render();
  await act(async () => byLabel('Edit question 2 part a').click());
  await settle();
  expect(byLabel('Question 2 part a text').textContent).toBe('Part');
  const save = [...document.querySelectorAll('button')].find(
    (item) => item.textContent === 'Save'
  )!;
  await act(async () => save.click());
  await settle();
  expect(vi.mocked(editAssignmentDraft).mock.calls[0][1][0].source_line).toBe(
    9
  );
});

it('shows a validation error and keeps the source', async () => {
  vi.mocked(editAssignmentDraft).mockResolvedValue({
    qa_markdown: 'X',
    preview: null,
    validation_error: 'Points must add up.',
  });
  await render();
  await act(async () => byLabel('Edit question 1').click());
  await settle();
  await act(async () =>
    [...document.querySelectorAll('button')]
      .find((item) => item.textContent === 'Save')!
      .click()
  );
  await settle();
  expect(document.body.textContent).toContain('Points must add up.');
  expect(onSourceChange).not.toHaveBeenCalled();
});

it('opens the header panel and saves the metadata', async () => {
  await render('s1');
  await act(async () => byLabel('Edit header').click());
  await settle();
  expect(document.body.textContent).toContain('Change the header layout');
  const inputs = [...document.querySelectorAll<HTMLInputElement>('input')];
  expect(inputs.map((input) => input.value)).toEqual([
    'Quiz',
    '2026-01-01',
    '30 min',
  ]);
  await act(async () =>
    [...document.querySelectorAll('button')]
      .find((item) => item.textContent === 'Save')!
      .click()
  );
  await settle();
  expect(vi.mocked(editAssignmentDraft).mock.calls[0][1]).toEqual([]);
  expect(vi.mocked(editAssignmentDraft).mock.calls[0][2]).toMatchObject({
    title: 'Quiz',
    date: '2026-01-01',
    time_limit: '30 min',
    instructions: 'Be kind.',
  });
});

it('points to Course settings when there is no style', async () => {
  await render(null);
  await act(async () => byLabel('Edit header').click());
  await settle();
  expect(document.body.textContent).toContain('Assignment styles');
});
