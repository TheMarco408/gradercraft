// @vitest-environment happy-dom
import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { AnswersRubricTable } from './answers-rubric-table';
import { saveRubric } from '@/api/queries';
import { KeyChanged, saveKeyChange } from '@/api/answer-key-save';

const rubric = [
  { label: 'Correct', points_delta: 0, default_comment: 'Well done.' },
  { label: 'Incorrect', points_delta: -4 },
];
const auth = vi.hoisted(() => ({
  value: { enabled: false } as { enabled: boolean; role?: string },
}));
vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => auth.value },
  isInstructor: (who?: { enabled: boolean; role?: string }) =>
    Boolean(who && (!who.enabled || who.role === 'instructor')),
}));
const keyData = vi.hoisted(() => ({
  qa: null as unknown,
  fields: null as unknown,
  check: null as unknown,
}));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, search }: { children?: ReactNode; search?: unknown }) => (
    <a href={`?view=${(search as { view: string }).view}`}>{children}</a>
  ),
}));
vi.mock('./duplicate-assignment-dialog', () => ({
  DuplicateAssignmentButton: () => null,
}));
vi.mock('@/api/queries', () => ({
  assignmentQAQuery: () => ({
    queryKey: ['qa'],
    queryFn: async () => keyData.qa,
  }),
  answerFieldsQuery: () => ({
    queryKey: ['fields'],
    queryFn: async () => keyData.fields,
  }),
  keyCheckQuery: () => ({
    queryKey: ['check'],
    queryFn: async () => keyData.check,
  }),
  saveRubric: vi.fn(async () => ({ problems: [] })),
}));
vi.mock('@/api/answer-key-save', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/api/answer-key-save')>()),
  saveKeyChange: vi.fn(async () => undefined),
  refreshKey: vi.fn(async () => undefined),
}));
vi.mock('./rubric-editor', () => ({
  RubricEditor: ({
    onChange,
  }: {
    onChange: (value: typeof rubric) => void;
  }) => (
    <button onClick={() => onChange([{ label: 'Only', points_delta: 0 }])}>
      change rubric
    </button>
  ),
}));

let root: Root;
let container: HTMLDivElement;
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  auth.value = { enabled: false };
  vi.mocked(saveRubric).mockClear();
  vi.mocked(saveKeyChange).mockClear();
  keyData.qa = {
    document: {
      questions: [
        {
          id: 'q1',
          prompt: 'Sum?',
          points: 4,
          answers: ['4'],
          rubric,
          source_line: 3,
        },
        {
          id: 'q2',
          prompt: 'Pick',
          points: 2,
          answers: [],
          rubric: [],
          source_line: 8,
        },
      ],
    },
  };
  keyData.fields = [
    {
      question_id: 'q1',
      label: '1',
      prompt: 'Sum?',
      points: 4,
      choices: [],
      answers: ['4'],
    },
    {
      question_id: 'q2',
      label: '2',
      prompt: 'Pick',
      points: 2,
      choices: [
        { label: 'A', text: 'Yes' },
        { label: 'B', text: 'No' },
      ],
      answers: ['A'],
    },
  ];
  keyData.check = {
    errors: [],
    warnings: [],
    problems: [
      { question_id: 'q2', version: null, message: 'is worth 0 points' },
    ],
  };
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

async function show(reason?: string) {
  await act(async () =>
    root.render(
      <QueryClientProvider
        client={
          new QueryClient({ defaultOptions: { queries: { retry: false } } })
        }
      >
        <AnswersRubricTable assignmentId="a1" editUnavailableReason={reason} />
      </QueryClientProvider>
    )
  );
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}
const field = (label: string) =>
  container.querySelector<HTMLInputElement>(`[aria-label="${label}"]`)!;
async function type(input: HTMLInputElement, value: string) {
  await act(async () => {
    const set = Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value'
    )!.set!;
    set.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
}
async function press(target: Element, key: string) {
  await act(async () => {
    target.dispatchEvent(
      new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })
    );
  });
}

it('shows each question with its points, answers, rubric and problems', async () => {
  await show();
  expect(container.textContent).toContain('Answers & rubric');
  expect(container.textContent).toContain('Edit questions & layout');
  expect(container.querySelector('a')?.getAttribute('href')).toBe(
    '?view=editor'
  );
  expect(field('Points, question 1').value).toBe('4');
  expect(field('Correct answer 1, question 1').value).toBe('4');
  expect(container.textContent).toContain('Well done.');
  expect(container.textContent).toContain('This question is worth 0 points.');
  const choiceA = container.querySelector<HTMLInputElement>(
    '[aria-label="Correct answers for question 2"] input[type=checkbox]'
  )!;
  expect(choiceA.checked).toBe(true);
});

it('saves a cell on Enter and puts it back on Esc', async () => {
  await show();
  const points = field('Points, question 1');
  await type(points, '5');
  await press(points, 'Escape');
  expect(field('Points, question 1').value).toBe('4');
  expect(saveKeyChange).not.toHaveBeenCalled();

  await type(field('Points, question 1'), '5');
  await press(field('Points, question 1'), 'Enter');
  expect(saveKeyChange).toHaveBeenCalledWith(
    expect.anything(),
    'a1',
    { questionId: 'q1', version: null },
    { kind: 'points', was: 4, now: 5 }
  );
});

it('saves several answers, and a multiple-choice letter picked from its choices', async () => {
  await show();
  await type(field('Correct answer 1, question 1'), 'four');
  await act(async () => {
    [...container.querySelectorAll('button')]
      .find((button) => button.textContent?.includes('Add another answer'))!
      .click();
  });
  await type(field('Correct answer 2, question 1'), '4.0');
  await press(field('Correct answer 2, question 1'), 'Enter');
  expect(saveKeyChange).toHaveBeenLastCalledWith(
    expect.anything(),
    'a1',
    { questionId: 'q1', version: null },
    { kind: 'answers', was: ['4'], now: ['four', '4.0'] }
  );

  const boxes = container.querySelectorAll<HTMLInputElement>(
    '[aria-label="Correct answers for question 2"] input[type=checkbox]'
  );
  await act(async () => boxes[1].click());
  await press(boxes[1], 'Enter');
  expect(saveKeyChange).toHaveBeenLastCalledWith(
    expect.anything(),
    'a1',
    { questionId: 'q2', version: null },
    { kind: 'answers', was: ['A'], now: ['A', 'B'] }
  );
});

it('shows the newer key instead of overwriting when the key changed', async () => {
  vi.mocked(saveKeyChange).mockRejectedValueOnce(
    new KeyChanged('This value was changed somewhere else since you opened it.')
  );
  await show();
  await type(field('Points, question 1'), '6');
  await press(field('Points, question 1'), 'Enter');
  expect(container.textContent).toContain('changed somewhere else');
  expect(container.textContent).toContain('nothing was overwritten');
});

it('saves a rubric against the rubric it opened', async () => {
  await show();
  await act(async () => {
    container
      .querySelector<HTMLButtonElement>(
        '[aria-label="Edit rubric, question 1"]'
      )!
      .click();
  });
  await act(async () => {
    [...container.querySelectorAll('button')]
      .find((button) => button.textContent === 'change rubric')!
      .click();
  });
  await act(async () => {
    [...container.querySelectorAll('button')]
      .find((button) => button.textContent === 'Save')!
      .click();
  });
  expect(saveRubric).toHaveBeenCalledWith('a1', 'q1', {
    version: null,
    rubric: [{ label: 'Only', points_delta: 0 }],
    expected_rubric: rubric,
  });
});

it('locks points and answers once grading began, but not rubrics', async () => {
  await show('Assignments with submissions cannot be edited.');
  expect(container.textContent).toContain('cannot be edited');
  expect(
    container.querySelector('[aria-label="Points, question 1"]')
  ).toBeNull();
  expect(
    container.querySelector('[aria-label="Edit rubric, question 1"]')
  ).not.toBeNull();
});

it('shows a grader the key read-only, with no way to change it', async () => {
  auth.value = { enabled: true, role: 'grader' };
  await show();
  expect(container.textContent).toContain(
    'Only instructors can change the answer key.'
  );
  expect(container.textContent).toContain('Sum?');
  expect(container.querySelector('[aria-label^="Edit rubric"]')).toBeNull();
  expect(container.querySelector('[aria-label^="Points"]')).toBeNull();
  expect(container.textContent).not.toContain('Edit questions');
});
