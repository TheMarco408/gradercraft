import { expect, it } from 'vitest';
import type { AnswerField, QAPreview } from '@/api/queries';
import {
  changeCount,
  defaultChoices,
  ImportOutOfDate,
  importEdits,
  type ReviewRow,
} from './answer-import';

const rubric = [
  { label: 'Correct', points_delta: 0 },
  { label: 'Partially Correct', points_delta: -2 },
  { label: 'Incorrect', points_delta: -4 },
];

const qa = {
  document: {
    questions: [
      {
        id: 'q1',
        prompt: 'Sum?',
        points: 4,
        answers: [],
        rubric,
        source_line: 3,
      },
      {
        id: 'q2',
        prompt: 'Parts',
        points: 6,
        answers: [],
        rubric: [],
        source_line: 9,
        subquestions: [
          {
            id: 'q2a',
            prompt: 'a',
            points: 3,
            answers: ['x'],
            rubric,
            source_line: 10,
          },
          {
            id: 'q2b',
            prompt: 'b',
            points: 3,
            answers: [],
            rubric,
            source_line: 14,
          },
        ],
      },
    ],
  },
} as unknown as QAPreview;

const field = (id: string, label: string, points: number, answers: string[]) =>
  ({
    question_id: id,
    label,
    prompt: label,
    points,
    choices: [],
    answers,
  }) as AnswerField;
const fields = [
  field('q1', '1', 4, []),
  field('q2a', '2a', 3, ['x']),
  field('q2b', '2b', 3, []),
];

const row = (over: Partial<ReviewRow>): ReviewRow => ({
  question_id: 'q1',
  version: null,
  label: '1',
  status: 'new',
  before_answers: [],
  after_answers: ['4'],
  before_points: 4,
  file_points: null,
  ...over,
});

it('keeps new and changed rows by default and leaves points alone', () => {
  const rows = [
    row({}),
    row({
      question_id: 'q2a',
      label: '2a',
      status: 'unchanged',
      before_answers: ['x'],
    }),
    row({ question_id: 'q2b', label: '2b', status: 'not_in_file' }),
    row({ question_id: 'q9', label: '9', problem: 'no option Z' }),
  ];
  const choices = defaultChoices(rows);
  expect(changeCount(rows, choices)).toBe(1);
  const edits = importEdits(qa, fields, rows, choices);
  expect(edits).toHaveLength(1);
  expect(edits[0]).toMatchObject({ source_line: 3, answers: ['4'], points: 4 });
});

it('drops a row the teacher unticks, and takes the file points only when asked', () => {
  const rows = [row({ file_points: 6 })];
  const dropped = importEdits(qa, fields, rows, {
    '/q1': { keep: false, usePoints: false },
  });
  expect(dropped).toEqual([]);
  const points = importEdits(qa, fields, rows, {
    '/q1': { keep: true, usePoints: true },
  });
  expect(points[0]).toMatchObject({ answers: ['4'], points: 6 });
  expect(points[0].rubric.map((item) => item.points_delta)).toEqual([
    0, -3, -6,
  ]);
});

it("takes the file's rubric as it is", () => {
  const filed = [
    { label: 'Right', points_delta: 0 },
    { label: 'Wrong', points_delta: -4 },
  ];
  const [edit] = importEdits(qa, fields, [row({ rubric: filed })], {
    '/q1': { keep: true, usePoints: false },
  });
  expect(edit.rubric).toEqual(filed);
});

it('updates a question that states its own total once, from all its changed parts', () => {
  const rows = [
    row({
      question_id: 'q2a',
      label: '2a',
      before_answers: ['x'],
      after_answers: ['x'],
      status: 'unchanged',
      before_points: 3,
      file_points: 4,
    }),
    row({
      question_id: 'q2b',
      label: '2b',
      before_points: 3,
      file_points: 5,
      after_answers: ['y'],
    }),
  ];
  const choices = {
    '/q2a': { keep: false, usePoints: true },
    '/q2b': { keep: true, usePoints: true },
  };
  const edits = importEdits(qa, fields, rows, choices);
  expect(changeCount(rows, choices)).toBe(2);
  expect(edits.map((edit) => [edit.source_line, edit.points])).toEqual([
    [10, 4],
    [14, 5],
    [9, 9],
  ]);
});

it('refuses rows when the key moved on since the file was read', () => {
  const stale = [row({ before_answers: ['old'] })];
  expect(() =>
    importEdits(qa, fields, stale, { '/q1': { keep: true, usePoints: false } })
  ).toThrow(ImportOutOfDate);
});
