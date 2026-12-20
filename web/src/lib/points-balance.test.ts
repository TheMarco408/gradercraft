import { describe, expect, it } from 'vitest';
import type { QAPreview, QuestionEdit } from '@/api/queries';
import {
  balanceRequest,
  balancedEdits,
  undoBalance,
  versionTotal,
} from './points-balance';
import { questionDraft } from './question-draft';
import { standardRubric } from './standard-rubric';

type Question = QAPreview['document']['questions'][number];

function question(
  line: number,
  points: number,
  extra: Partial<Question> = {}
): Question {
  return {
    id: `q${line}`,
    source_line: line,
    prompt: `Question ${line}`,
    points,
    answers: [],
    rubric: standardRubric(points, 0.5),
    correct_choice_labels: [],
    outcomes: [],
    ...extra,
  } as Question;
}

const questions = [
  question(1, 10),
  question(5, 4, { subquestions: [question(6, 1), question(9, 3)] }),
];

describe('versionTotal', () => {
  it('counts parts, not the parent', () => {
    expect(versionTotal(questions)).toBe(14);
  });
});

describe('balanceRequest', () => {
  it('sends points, parts and pins in order', () => {
    expect(balanceRequest(questions, new Set([5]))).toEqual([
      { points: 10, parts: [], pinned: false },
      { points: 4, parts: [1, 3], pinned: true },
    ]);
  });
});

describe('balancedEdits and undoBalance', () => {
  const result = {
    questions: [
      { points: 20, parts: [] },
      { points: 8, parts: [2, 6] },
    ],
  };
  const editFor = (q: Question) => questionDraft(q, '');

  it('sets points, rescales rubrics and follows parts in the parent', () => {
    const { edits, before } = balancedEdits(questions, result, editFor);
    const byLine = Object.fromEntries(
      edits.map((edit) => [edit.source_line, edit])
    );
    expect(byLine[1].points).toBe(20);
    expect(byLine[1].rubric.map((item) => item.points_delta)).toEqual([
      0, -10, -20,
    ]);
    expect([byLine[6].points, byLine[9].points, byLine[5].points]).toEqual([
      2, 6, 8,
    ]);
    expect(before[1]).toEqual({ points: 10, rubric: standardRubric(10, 0.5) });
  });

  it('leaves questions whose points do not change', () => {
    const same = {
      questions: [
        { points: 10, parts: [] },
        { points: 4, parts: [1, 3] },
      ],
    };
    expect(balancedEdits(questions, same, editFor).edits).toEqual([]);
  });

  it('undo restores points and rubric but keeps later changes', () => {
    const { edits, before } = balancedEdits(questions, result, editFor);
    const current: Record<number, QuestionEdit> = Object.fromEntries(
      edits.map((edit) => [
        edit.source_line,
        { ...edit, prompt: 'Changed later' },
      ])
    );
    const undone = undoBalance(before, (line) => current[line]);
    const first = undone.find((edit) => edit.source_line === 1)!;
    expect(first.points).toBe(10);
    expect(first.prompt).toBe('Changed later');
    expect(first.rubric).toEqual(standardRubric(10, 0.5));
  });
});

describe('standardRubric', () => {
  it('takes the partial fraction off for partial credit', () => {
    expect(standardRubric(10, 0.5)).toEqual([
      { label: 'Correct', points_delta: 0 },
      { label: 'Partially Correct', points_delta: -5 },
      { label: 'Incorrect', points_delta: -10 },
    ]);
    expect(standardRubric(2.5, 0.5)[1].points_delta).toBe(-1.25);
    expect(standardRubric(3, 1 / 3)[1].points_delta).toBe(-1);
  });
});
