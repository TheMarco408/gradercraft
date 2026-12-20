import { expect, it } from 'vitest';
import type { AnswerField, QAPreview } from '@/api/queries';
import {
  answersEdit,
  cleanAnswers,
  findKeyItem,
  itemCredit,
  keyRows,
  pointsEdits,
  shortTitle,
} from './answer-key-rows';

const rubric = [
  { label: 'Correct', points_delta: 0 },
  { label: 'Partially Correct', points_delta: -2 },
  { label: 'Incorrect', points_delta: -4 },
];
const part = (id: string, points: number, extra = {}) => ({
  id,
  prompt: `Part ${id}`,
  points,
  answers: [],
  rubric: [],
  source_line: 20 + points,
  ...extra,
});
const qa = {
  document: {
    questions: [
      {
        id: 'q1',
        prompt: 'What is **2+2**?\nExplain.',
        points: 4,
        answers: ['4', 'four'],
        rubric,
        source_line: 5,
      },
      {
        id: 'q2',
        prompt: 'Pick one.',
        points: 2,
        answers: [],
        choices: [
          { label: 'A', text: 'Yes' },
          { label: 'B', text: 'No' },
        ],
        correct_choice_label: 'B',
        correct_choice_labels: ['B'],
        rubric: [],
        source_line: 9,
      },
      {
        id: 'q3',
        prompt: 'Both parts',
        points: 5,
        answers: [],
        rubric: [],
        source_line: 12,
        subquestions: [part('q3a', 3), part('q3b', 2)],
      },
    ],
  },
} as unknown as QAPreview;
const field = (patch: Partial<AnswerField>): AnswerField => ({
  question_id: 'q1',
  label: '1',
  prompt: 'What is **2+2**?\nExplain.',
  points: 4,
  choices: [],
  answers: ['4', 'four'],
  ...patch,
});

it('makes one row per gradable question or part, with its problems', () => {
  const rows = keyRows(
    qa,
    [
      field({}),
      field({
        question_id: 'q3a',
        label: '3a',
        prompt: 'Part q3a',
        points: 3,
        answers: [],
      }),
    ],
    [
      { question_id: 'q3a', version: null, message: 'is worth 0 points' },
      { question_id: 'q1', version: 'B', message: 'is for another version' },
    ]
  );
  expect(rows.map((row) => [row.number, row.title, row.points])).toEqual([
    ['1', 'What is 2+2?', 4],
    ['3a', 'Part q3a', 3],
  ]);
  expect(rows[0].rubric).toEqual(rubric);
  expect(rows[0].problems).toEqual([]);
  expect(rows[1].problems).toEqual(['is worth 0 points']);
});

it('shortens a long title to its first line', () => {
  expect(shortTitle('\n  First   line\nsecond')).toBe('First line');
  expect(shortTitle('x'.repeat(200))).toHaveLength(80);
});

it('finds a part with the question it belongs to', () => {
  const found = findKeyItem(qa, 'q3b', null);
  expect(found?.item.id).toBe('q3b');
  expect(found?.parent?.id).toBe('q3');
  expect(findKeyItem(qa, 'q3', null)?.hasParts).toBe(true);
  expect(findKeyItem(qa, 'nope', null)).toBeNull();
});

it('trims answers and capitalizes the letters of a multiple-choice answer', () => {
  expect(cleanAnswers([' four ', '', 'x'], false)).toEqual(['four', 'x']);
  expect(cleanAnswers(['b', ' '], true)).toEqual(['B']);
});

it('edits answers as the question editor would send them', () => {
  const text = answersEdit(findKeyItem(qa, 'q1', null)!, field({}), null, [
    ' 4 ',
    '',
    'IV',
  ]);
  expect(text).toMatchObject({
    source_line: 5,
    answers: ['4', 'IV'],
    points: 4,
    version: null,
    correct_choice_labels: [],
  });
  const choice = answersEdit(
    findKeyItem(qa, 'q2', null)!,
    field({
      question_id: 'q2',
      choices: [
        { label: 'A', text: 'Yes' },
        { label: 'B', text: 'No' },
      ],
    }),
    null,
    ['a']
  );
  expect(choice).toMatchObject({ answers: [], correct_choice_labels: ['A'] });
  expect(choice?.prompt).toBe('Pick one.');
});

it('turns the option lines of a drafted question into choices', () => {
  const drafted = {
    document: {
      questions: [
        {
          id: 'q1',
          prompt: 'Pick\nA) Yes\nB) No',
          points: 1,
          answers: [],
          rubric: [],
          source_line: 4,
        },
      ],
    },
  } as unknown as QAPreview;
  const options = field({
    prompt: 'Pick',
    points: 1,
    answers: [],
    choices: [
      { label: 'A', text: 'Yes' },
      { label: 'B', text: 'No' },
    ],
  });
  const item = findKeyItem(drafted, 'q1', null)!;
  expect(answersEdit(item, options, null, [])).toBeNull();
  expect(answersEdit(item, options, null, ['B'])).toMatchObject({
    prompt: 'Pick',
    choices: [
      { label: 'A', text: 'Yes' },
      { label: 'B', text: 'No' },
    ],
    correct_choice_labels: ['B'],
  });
});

it('rescales the rubric with the points, and a stated total follows its parts', () => {
  const [edit] = pointsEdits(findKeyItem(qa, 'q1', null)!, null, 8);
  expect(edit.points).toBe(8);
  expect(edit.rubric.map((item) => item.points_delta)).toEqual([0, -4, -8]);

  const edits = pointsEdits(findKeyItem(qa, 'q3b', null)!, null, 4);
  expect(edits.map((item) => [item.source_line, item.points])).toEqual([
    [22, 4],
    [12, 7],
  ]);
});

it('bands rubric items by credit, whichever way the rubric scores', () => {
  const credits = (items: typeof rubric, points: number) =>
    items.map((item) => itemCredit(items, points, item));
  expect(credits(rubric, 4)).toEqual(['full', 'partial', 'none']);
  const award = [
    { label: 'Correct', points_delta: 4 },
    { label: 'Partially Correct', points_delta: 2 },
    { label: 'Incorrect', points_delta: 0 },
  ];
  expect(credits(award, 4)).toEqual(['full', 'partial', 'none']);
  expect(itemCredit(rubric, 4, { label: 'Bonus', points_delta: 1 })).toBe(
    'bonus'
  );
});
