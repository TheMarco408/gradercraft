import { expect, it } from 'vitest';
import type { Question, Submission } from '@/api/queries';
import {
  criterionName,
  firstUngraded,
  nextUngraded,
  rubricItemCredit,
  rubricScore,
  scoreCredit,
  selectRubric,
} from './grading';

const question: Question = {
  id: 'q1',
  prompt: '',
  images: [],
  answer_images: [],
  possible_points: 10,
  question_type: 'free_response',
  expected_answers: [],
  rubric: [
    {
      label: 'Correct',
      points_delta: 0,
      kind: 'correct',
      selection_mode: 'exclusive',
      default_comment: null,
    },
    {
      label: 'Method',
      points_delta: -3,
      kind: 'partial',
      selection_mode: 'checklist',
      default_comment: null,
    },
    {
      label: 'Units',
      points_delta: -2,
      kind: 'partial',
      selection_mode: 'checklist',
      default_comment: null,
    },
    {
      label: 'Bonus',
      points_delta: 2,
      kind: 'bonus',
      selection_mode: 'exclusive',
      default_comment: null,
    },
  ],
};

it('replaces exclusive items, accumulates checklist items, and preserves bonus credit like the TUI', () => {
  let labels = selectRubric(question, ['Correct', 'Bonus'], 1);
  expect(labels).toEqual(['Bonus', 'Method']);
  labels = selectRubric(question, labels, 2);
  expect(rubricScore(question, labels)).toBe(7);
  labels = selectRubric(question, labels, 0);
  expect(labels).toEqual(['Bonus', 'Correct']);
  expect(rubricScore(question, labels)).toBe(12);
  expect(selectRubric(question, labels, 0)).toEqual(labels);
  expect(selectRubric(question, labels, 3)).toEqual(['Correct']);
});

it('distinguishes ungraded from zero and adds bonuses after clamping', () => {
  expect(rubricScore(question, [])).toBeNull();
  const positive: Question = {
    ...question,
    rubric: question.rubric.map((option) => ({
      ...option,
      points_delta: Math.abs(option.points_delta),
    })),
  };
  expect(rubricScore(positive, ['Correct'])).toBe(0);
  expect(rubricScore(positive, ['Method', 'Units', 'Bonus'])).toBe(7);
});

it('colors each rubric item by the credit it gives alone, for deduction and points-up rubrics', () => {
  const credit = (q: Question) =>
    q.rubric.map((option) => rubricItemCredit(q, option));
  expect(credit(question)).toEqual(['full', 'partial', 'partial', 'bonus']);
  const pointsUp: Question = {
    ...question,
    rubric: [
      { ...question.rubric[0], label: 'Correct', points_delta: 10 },
      { ...question.rubric[1], label: 'Half', points_delta: 5 },
      { ...question.rubric[1], label: 'Wrong', points_delta: 0 },
      question.rubric[3],
    ],
  };
  expect(credit(pointsUp)).toEqual(['full', 'partial', 'none', 'bonus']);
  const allOff: Question = {
    ...question,
    rubric: [{ ...question.rubric[1], label: 'Blank', points_delta: -10 }],
  };
  expect(credit(allOff)).toEqual(['none']);
});

it('colors a score by its share of the points', () => {
  expect(scoreCredit(null, 10)).toBeNull();
  expect(scoreCredit(0, 10)).toBe('none');
  expect(scoreCredit(4.5, 10)).toBe('partial');
  expect(scoreCredit(10, 10)).toBe('full');
  expect(scoreCredit(12, 10)).toBe('full');
});

it('wraps the ungraded queue, skipping zero scores, missing responses, and the current submission', () => {
  const submissions: Submission[] = [
    {
      student_name: '',
      student_id: '',
      id: 1,
      version: null,
      name_image_url: null,
      id_image_url: null,
      match_percent: null,
      read_from_page: false,
      candidates: [],
      late: false,
      question_scores: { q1: null },
    },
    {
      student_name: '',
      student_id: '',
      id: 2,
      version: 'B',
      name_image_url: null,
      id_image_url: null,
      match_percent: null,
      read_from_page: false,
      candidates: [],
      late: false,
      question_scores: {},
    },
    {
      student_name: '',
      student_id: '',
      id: 3,
      version: null,
      name_image_url: null,
      id_image_url: null,
      match_percent: null,
      read_from_page: false,
      candidates: [],
      late: false,
      question_scores: { q1: 0 },
    },
    {
      student_name: '',
      student_id: '',
      id: 4,
      version: null,
      name_image_url: null,
      id_image_url: null,
      match_percent: null,
      read_from_page: false,
      candidates: [],
      late: false,
      question_scores: { q1: null },
    },
  ];
  expect(nextUngraded(submissions, 1, 'q1')?.id).toBe(4);
  expect(nextUngraded(submissions, 4, 'q1')?.id).toBe(1);
  expect(nextUngraded(submissions.slice(0, 3), 1, 'q1')).toBeUndefined();
});

it('selects the first ungraded response across submissions and questions', () => {
  const submissions: Submission[] = [
    {
      student_name: '',
      student_id: '',
      id: 1,
      version: null,
      name_image_url: null,
      id_image_url: null,
      match_percent: null,
      read_from_page: false,
      candidates: [],
      late: false,
      question_scores: { q1: 0, q2: 5 },
    },
    {
      student_name: '',
      student_id: '',
      id: 2,
      version: 'B',
      name_image_url: null,
      id_image_url: null,
      match_percent: null,
      read_from_page: false,
      candidates: [],
      late: false,
      question_scores: { q1: 3, q2: null, q3: null },
    },
  ];

  expect(firstUngraded(submissions)).toEqual({
    submission: 2,
    question: 'q2',
  });
  expect(
    firstUngraded(
      submissions.map((submission) => ({
        ...submission,
        question_scores: Object.fromEntries(
          Object.keys(submission.question_scores).map((id) => [id, 0])
        ),
      }))
    )
  ).toBeUndefined();
});

it('finds ungraded answers in question order, not text order', () => {
  const paper = (id: number, question_scores: Submission['question_scores']) =>
    ({ id, question_scores }) as Submission;
  const submissions = [
    paper(1, { q10: null, q1a: 2, q1b: null, q2: 1 }),
    paper(2, { q10: null, q1a: null, q1b: 1, q2: 1 }),
  ];
  expect(firstUngraded(submissions)).toEqual({
    submission: 2,
    question: 'q1a',
  });
  expect(firstUngraded(submissions, { after: 'q1a' })).toEqual({
    submission: 1,
    question: 'q1b',
  });
  expect(firstUngraded(submissions, { after: 'q2' })?.question).toBe('q10');
  // Behind the last question it starts over, without that question.
  expect(firstUngraded(submissions, { after: 'q10' })?.question).toBe('q1a');
  expect(
    firstUngraded(submissions, { include: (id) => id === 'q2' })
  ).toBeUndefined();
});

it('lets one criterion stand for a group with one choice, and names it without the group', () => {
  const inGroup = (name: string, group: string, pick_one?: boolean) => ({
    label: `Partially Correct - ${group} - ${name}`,
    points_delta: -1,
    kind: 'partial' as const,
    selection_mode: 'checklist' as const,
    default_comment: null,
    group,
    ...(pick_one && { pick_one }),
  });
  const grouped: Question = {
    ...question,
    rubric: [
      inGroup('Semicolon', 'Syntax'),
      inGroup('Return', 'Syntax'),
      inGroup('Mostly', 'Logic', true),
      inGroup('Barely', 'Logic', true),
      question.rubric[1],
    ],
  };
  const names = (labels: string[]) =>
    labels.map((label) =>
      criterionName(grouped.rubric.find((item) => item.label === label)!)
    );
  let labels: string[] = [];
  for (const index of [0, 1, 2, 4])
    labels = selectRubric(grouped, labels, index);
  expect(names(labels)).toEqual(['Semicolon', 'Return', 'Mostly', 'Method']);
  // The other criterion of the group replaces the chosen one; the rest stay.
  labels = selectRubric(grouped, labels, 3);
  expect(names(labels)).toEqual(['Semicolon', 'Return', 'Method', 'Barely']);
  // Clicking the chosen one again takes it away.
  expect(names(selectRubric(grouped, labels, 3))).toEqual([
    'Semicolon',
    'Return',
    'Method',
  ]);
});
