import { QueryClient } from '@tanstack/react-query';
import { beforeEach, expect, it, vi } from 'vitest';
import { KeyChanged, saveKeyChange } from './answer-key-save';
import { editAssignmentDraft, updateAssignment } from './queries';

const state = vi.hoisted(() => ({ points: 4, answers: ['4'] }));
vi.mock('./queries', () => ({
  assignmentSourceQuery: () => ({
    queryKey: ['source'],
    queryFn: async () => ({ qa_markdown: 'the key' }),
  }),
  assignmentQAQuery: () => ({
    queryKey: ['qa'],
    queryFn: async () => ({
      document: {
        questions: [
          {
            id: 'q1',
            prompt: 'Sum?',
            points: state.points,
            answers: state.answers,
            rubric: [],
            source_line: 3,
          },
        ],
      },
    }),
  }),
  answerFieldsQuery: () => ({
    queryKey: ['fields'],
    queryFn: async () => [
      {
        question_id: 'q1',
        label: '1',
        prompt: 'Sum?',
        points: state.points,
        choices: [],
        answers: state.answers,
      },
    ],
  }),
  keyCheckQuery: () => ({ queryKey: ['check'], queryFn: async () => ({}) }),
  editAssignmentDraft: vi.fn(async () => ({
    qa_markdown: 'the edited key',
    validation_error: null,
  })),
  updateAssignment: vi.fn(async () => ({})),
}));

const target = { questionId: 'q1', version: null };
let client: QueryClient;
beforeEach(() => {
  state.points = 4;
  state.answers = ['4'];
  vi.mocked(editAssignmentDraft).mockClear();
  vi.mocked(updateAssignment).mockClear();
  client = new QueryClient();
});

it('saves a cell as an edit of the current key, checked against that key', async () => {
  await saveKeyChange(client, 'a1', target, {
    kind: 'answers',
    was: ['4'],
    now: ['4', 'four'],
  });
  const [text, edits, metadata] = vi.mocked(editAssignmentDraft).mock.calls[0];
  expect(text).toBe('the key');
  expect(edits).toMatchObject([{ source_line: 3, answers: ['4', 'four'] }]);
  expect(metadata).toBeNull();
  expect(updateAssignment).toHaveBeenCalledWith(
    'a1',
    'the edited key',
    'the key'
  );
});

it('does not overwrite a cell that someone else changed', async () => {
  state.points = 6;
  await expect(
    saveKeyChange(client, 'a1', target, { kind: 'points', was: 4, now: 5 })
  ).rejects.toBeInstanceOf(KeyChanged);
  expect(updateAssignment).not.toHaveBeenCalled();
});

it('reports a validation error before anything is saved', async () => {
  vi.mocked(editAssignmentDraft).mockResolvedValueOnce({
    qa_markdown: 'x',
    validation_error: 'Bad points.',
  } as never);
  await expect(
    saveKeyChange(client, 'a1', target, { kind: 'points', was: 4, now: 5 })
  ).rejects.toThrow('Bad points.');
  expect(updateAssignment).not.toHaveBeenCalled();
});
