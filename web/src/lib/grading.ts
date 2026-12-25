/** Grading rules the Grade page shares: what to grade next, and what chosen
 * rubric items are worth. The server calculates the score that is saved. */
import type { Question, Submission } from '@/api/queries';

export type GradingSelection = {
  submission: number;
  question: string;
};

/** Compares question ids as a person counts: q1a, q1b, q2, q10. Plain text
 * order, which the server's `question_scores` has, puts q10 before q1a. */
const questionOrder = new Intl.Collator('en', { numeric: true }).compare;

/**
 * The first response that still needs a grade: the earliest question with one,
 * and the first submission missing it. With `after`, the search starts behind
 * that question, wraps once, and leaves the question itself out. `include`
 * limits it to some questions. `undefined` when nothing is left.
 */
export function firstUngraded(
  submissions: Submission[],
  {
    after,
    include = () => true,
  }: { after?: string; include?: (question: string) => boolean } = {}
): GradingSelection | undefined {
  const ids = [
    ...new Set(
      submissions.flatMap((item) => Object.keys(item.question_scores))
    ),
  ]
    .filter(include)
    .sort(questionOrder);
  const ordered =
    after === undefined
      ? ids
      : [
          ...ids.filter((id) => questionOrder(id, after) > 0),
          ...ids.filter((id) => questionOrder(id, after) < 0),
        ];
  for (const question of ordered) {
    const submission = submissions.find(
      (item) => item.question_scores[question] === null
    );
    if (submission) return { submission: submission.id, question };
  }
  return undefined;
}

/** The labels chosen after a click on the rubric item at `index`: it is added
 * or taken away, and the items it cannot stand next to are dropped. In a group
 * with one choice, that is the group's other criteria. */
export function selectRubric(
  question: Question,
  labels: string[],
  index: number
) {
  const option = question.rubric[index];
  if (!option) return labels;
  const keep = labels.filter((label) => {
    const item = question.rubric.find((candidate) => candidate.label === label);
    if (!item) return false;
    if (option.kind === 'bonus') return true;
    if (item.kind === 'bonus') return true;
    if (
      option.pick_one &&
      item.pick_one &&
      item.group === option.group &&
      item.label !== option.label
    )
      return false;
    return (
      option.selection_mode === 'checklist' &&
      item.selection_mode === 'checklist'
    );
  });
  if (option.kind !== 'bonus' && option.selection_mode === 'exclusive') {
    return [...keep, option.label];
  }
  return keep.includes(option.label)
    ? keep.filter((label) => label !== option.label)
    : [...keep, option.label];
}

/** A rubric item's name as shown under its group's heading: its label without
 * "Partially Correct" and the group. An item in no group keeps its label. */
export function criterionName(option: Question['rubric'][number]) {
  if (!option.group) return option.label;
  const prefix = `Partially Correct - ${option.group} - `;
  return option.label.startsWith(prefix)
    ? option.label.slice(prefix.length)
    : option.label;
}

/** Preview the score the chosen rubric items give; the server calculates the saved score. */
export function rubricScore(question: Question, labels: string[]) {
  const selected = question.rubric.filter((option) =>
    labels.includes(option.label)
  );
  if (!selected.length) return null;
  const base = question.rubric.filter((option) => option.kind !== 'bonus');
  const positive =
    base.some((option) => option.points_delta > 1e-6) &&
    !base.some((option) => option.points_delta < -1e-6);
  const total = selected
    .filter((option) => option.kind !== 'bonus')
    .reduce(
      (sum, option) => sum + option.points_delta,
      positive ? 0 : question.possible_points
    );
  const bonus = selected
    .filter((option) => option.kind === 'bonus')
    .reduce((sum, option) => sum + option.points_delta, 0);
  return Math.max(0, Math.min(total, question.possible_points)) + bonus;
}

/** Wrap once and skip missing responses, which cannot be graded. */
export function nextUngraded(
  submissions: Submission[],
  currentId: number,
  questionId: string
) {
  const index = submissions.findIndex((item) => item.id === currentId);
  const remaining = [
    ...submissions.slice(index + 1),
    ...submissions.slice(0, index),
  ];
  return remaining.find((item) => item.question_scores[questionId] === null);
}

/** How much a rubric item or score is worth: colors the Modern style. */
export type Credit = 'full' | 'partial' | 'none' | 'bonus';

const EPSILON = 1e-6;

function creditOfFraction(earned: number, possible: number): Credit {
  if (possible <= EPSILON) return earned > EPSILON ? 'full' : 'none';
  if (earned >= possible - EPSILON) return 'full';
  if (earned <= EPSILON) return 'none';
  return 'partial';
}

/** The score choosing this item alone gives, under the same rule as `rubricScore`. */
export function rubricItemCredit(
  question: Question,
  option: Question['rubric'][number]
): Credit {
  if (option.kind === 'bonus') return 'bonus';
  const base = question.rubric.filter((item) => item.kind !== 'bonus');
  const positive =
    base.some((item) => item.points_delta > EPSILON) &&
    !base.some((item) => item.points_delta < -EPSILON);
  const possible = question.possible_points;
  return creditOfFraction(
    positive ? option.points_delta : possible + option.points_delta,
    possible
  );
}

/** A score's share of the question's points; `null` when ungraded. */
export function scoreCredit(
  score: number | null,
  possible: number
): Exclude<Credit, 'bonus'> | null {
  if (score === null) return null;
  return creditOfFraction(score, possible) as Exclude<Credit, 'bonus'>;
}
