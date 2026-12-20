import type { QuestionEdit } from '@/api/queries';
import type { KeyRow } from '@/lib/answer-key-rows';

type Item = QuestionEdit['rubric'][number];

/** The course default when the settings have not loaded. */
export const DEFAULT_POINTS = { default_points: 10, partial_fraction: 0.5 };

/**
 * The rubric a new question starts with: nothing off when correct,
 * `partialFraction` of the points off when partly correct, everything off
 * when incorrect.
 */
export function standardRubric(
  points: number,
  partialFraction: number
): Item[] {
  const partial = Math.round(points * partialFraction * 100) / 100;
  return [
    { label: 'Correct', points_delta: 0 },
    { label: 'Partially Correct', points_delta: partial ? -partial : 0 },
    { label: 'Incorrect', points_delta: points ? -points : 0 },
  ];
}

/**
 * The key **Start assignment** begins with: one question with no text (its
 * fields show grey placeholders) and the standard rubric, like a question
 * from **Add question**. Lines as `standard_rubric_lines` writes them.
 */
export function starterKey(points: number, partialFraction: number) {
  const rubric = standardRubric(points, partialFraction).map(
    ({ label, points_delta }) =>
      `    - ${label} (${points_delta ? points_delta : '+0'})`
  );
  return [
    '---',
    'title: Untitled assignment',
    '---',
    '',
    `- (${points} points)`,
    '  - **Rubric**',
    ...rubric,
    '',
  ].join('\n');
}

/** What "Add standard rubrics" will give one question or part. */
export type RubricFill = { row: KeyRow; rubric: Item[] };

/**
 * The questions and parts that have no rubric yet, each with the standard
 * rubric scaled to its points (the preview and the save use this one list).
 * One that already has a rubric is never in it, and neither is one worth
 * nothing.
 */
export function standardRubricFills(
  rows: readonly KeyRow[],
  partialFraction: number
): RubricFill[] {
  return rows
    .filter((row) => !row.rubric.length && row.points > 0)
    .map((row) => ({
      row,
      rubric: standardRubric(row.points, partialFraction),
    }));
}
