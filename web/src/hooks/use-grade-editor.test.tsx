// @vitest-environment happy-dom
import { act, useEffect } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ApiError } from '@/api/client';
import {
  confirmAiDraft,
  saveAnswer,
  type Answer,
  type Question,
} from '@/api/queries';
import { useGradeEditor } from './use-grade-editor';

vi.mock('@tanstack/react-router', () => ({
  useBlocker: () => ({ status: 'idle' }),
}));
vi.mock('@/hooks/use-grading-hotkeys', () => ({
  useGradingHotkeys: () => undefined,
}));
vi.mock('@/api/queries', () => ({
  answerQuery: (a: string, s: number, q: string) => ({
    queryKey: ['answer', a, s, q],
    queryFn: async () => answer,
  }),
  submissionsQuery: (a: string) => ({
    queryKey: ['submissions', a],
    queryFn: async () => [],
  }),
  saveAnswer: vi.fn(),
  confirmAiDraft: vi.fn(),
}));

const question = {
  id: 'q1',
  possible_points: 2,
  rubric: [],
} as unknown as Question;
const answer = {
  workspace_id: 'w',
  submission_id: 1,
  revision: '0',
  context_revision: 'c',
  analysis: '',
  score_mode: 'manual',
  rubric_labels: [],
  points_awarded: null,
} as unknown as Answer;

// The answer the editor opens; a test may put an AI grade in its place.
let opened = answer;

let root: Root;
let container: HTMLDivElement;
let editor: ReturnType<typeof useGradeEditor>;

const onNext = vi.fn();
let hasNext = false;

function Probe() {
  const value = useGradeEditor({
    assignmentId: 'a',
    question,
    answer: opened,
    navigating: false,
    onNext: hasNext ? onNext : undefined,
  });
  useEffect(() => {
    editor = value;
  });
  return null;
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(saveAnswer).mockReset();
  vi.mocked(confirmAiDraft).mockReset();
  opened = answer;
  onNext.mockReset();
  hasNext = false;
  localStorage.clear();
  container = document.createElement('div');
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
});

async function mount() {
  await act(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <Probe />
      </QueryClientProvider>
    )
  );
}

async function typeAndSave() {
  await act(async () =>
    editor.change({ ...editor.draft, analysis: 'Looks right' })
  );
  await act(async () => {
    await editor.persist();
  });
}

const refused = () =>
  new ApiError(409, {
    detail: 'This question is assigned to ana@example.edu.',
    assigned_to: 'ana@example.edu',
  });

it('asks before saving a question assigned to someone else, then resends it confirmed', async () => {
  vi.mocked(saveAnswer)
    .mockRejectedValueOnce(refused())
    .mockResolvedValue({ answer: { ...answer, revision: '1' } });
  await mount();
  await typeAndSave();

  expect(editor.assignedTo).toBe('ana@example.edu');
  expect(editor.error).toBe('');
  expect(vi.mocked(saveAnswer).mock.calls[0][3].confirm_assigned).toBe(false);

  await act(async () => editor.confirmAssigned());
  await act(async () => {
    await Promise.resolve();
  });

  const calls = vi.mocked(saveAnswer).mock.calls;
  expect(calls).toHaveLength(2);
  expect(calls[1][3].confirm_assigned).toBe(true);
  // The same request again, not a new one.
  expect(calls[1][3].request_id).toBe(calls[0][3].request_id);
  expect(editor.assignedTo).toBeNull();
  expect(editor.saved.revision).toBe('1');
});

it('keeps the grade unsaved when the person declines', async () => {
  vi.mocked(saveAnswer).mockRejectedValue(refused());
  await mount();
  await typeAndSave();
  await act(async () => editor.declineAssigned());

  expect(editor.assignedTo).toBeNull();
  expect(editor.error).toBe(
    'Not saved: this question is assigned to ana@example.edu.'
  );
  expect(saveAnswerCalls()).toBe(1);
});

it.each([true, false])(
  'save and next moves on, or says nothing is left (next: %s)',
  async (next) => {
    hasNext = next;
    vi.mocked(saveAnswer).mockResolvedValue({
      answer: { ...answer, revision: '1', analysis: 'Looks right' },
    });
    await mount();
    await act(async () =>
      editor.change({ ...editor.draft, analysis: 'Looks right' })
    );
    await act(async () => {
      await editor.persist(true);
    });
    expect(saveAnswerCalls()).toBe(1);
    expect(onNext).toHaveBeenCalledTimes(next ? 1 : 0);
    expect(editor.message).toBe(
      next ? 'Saved' : 'Saved. Nothing left to grade.'
    );
  }
);

function saveAnswerCalls() {
  return vi.mocked(saveAnswer).mock.calls.length;
}

// An AI's grade of 2 points that nobody has reviewed yet.
const drafted = {
  ...answer,
  points_awarded: 2,
  analysis: '[AI · 90% · m (service)] Right.',
} as Answer;

it('Confirm & next confirms an unchanged AI grade, then goes on', async () => {
  hasNext = true;
  opened = drafted;
  const confirmed = {
    ...drafted,
    revision: '1',
    analysis: '[AI · 90% · m (service) · confirmed] Right.',
  };
  vi.mocked(confirmAiDraft).mockResolvedValue({ answer: confirmed });
  await mount();
  await act(async () => {
    await editor.persist(true);
  });
  // Nothing was typed, so there is nothing to save: only the confirm goes.
  expect(saveAnswerCalls()).toBe(0);
  expect(vi.mocked(confirmAiDraft).mock.calls).toEqual([['a', drafted]]);
  expect(onNext).toHaveBeenCalledTimes(1);
  expect(editor.saved.analysis).toBe(confirmed.analysis);
  expect(editor.draft.analysis).toBe(confirmed.analysis);
});

it('Confirm & next saves a changed AI grade without confirming it', async () => {
  hasNext = true;
  opened = drafted;
  // The server marks a person's changed score as reviewed.
  vi.mocked(saveAnswer).mockResolvedValue({
    answer: {
      ...drafted,
      revision: '1',
      points_awarded: 1,
      analysis: '[AI · 90% · m (service) · overridden] Right.',
    },
  });
  await mount();
  await act(async () => editor.change({ ...editor.draft, score: '1' }));
  await act(async () => {
    await editor.persist(true);
  });
  expect(saveAnswerCalls()).toBe(1);
  expect(confirmAiDraft).not.toHaveBeenCalled();
  expect(onNext).toHaveBeenCalledTimes(1);
});

it('stays on the answer when the confirm is refused', async () => {
  hasNext = true;
  opened = drafted;
  vi.mocked(confirmAiDraft).mockRejectedValue(
    new ApiError(409, { detail: 'This answer changed.' })
  );
  await mount();
  await act(async () => {
    await editor.persist(true);
  });
  expect(onNext).not.toHaveBeenCalled();
  expect(editor.confirmError).toBe('This answer changed.');
});
