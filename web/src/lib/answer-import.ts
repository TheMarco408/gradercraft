import type {
  AnswerField,
  QAPreview,
  QuestionEdit,
  RubricItem,
} from '@/api/queries';
import type { components } from '@/api/schema';
import {
  answersEdit,
  findKeyItem,
  rowKey,
  sameList,
} from '@/lib/answer-key-rows';
import { questionDraft } from '@/lib/question-draft';
import { rescaleRubric } from '@/lib/rubric-points';

export type AnswerImportReview = components['schemas']['ImportReview'];
export type ReviewRow = components['schemas']['ReviewRow'];

/** What the teacher chose for one row of the review. */
export type RowChoice = {
  /** Take the file's answers (and rubric) for this question. */
  keep: boolean;
  /** Also take the file's points; off by default, the assignment's own stay. */
  usePoints: boolean;
};

export const reviewKey = (row: ReviewRow) =>
  rowKey(row.question_id, row.version ?? null);

/** Whether the row changes anything the teacher may keep. */
export const isApplicable = (row: ReviewRow) =>
  !row.problem && (row.status === 'new' || row.status === 'changed');

/** Whether the file's points differ from the assignment's for this row. */
export const pointsDiffer = (row: ReviewRow) =>
  !row.problem &&
  row.file_points != null &&
  row.file_points !== row.before_points;

/** The starting choices: every new or changed row kept, points left alone. */
export function defaultChoices(
  rows: readonly ReviewRow[]
): Record<string, RowChoice> {
  return Object.fromEntries(
    rows.map((row) => [
      reviewKey(row),
      { keep: isApplicable(row), usePoints: false },
    ])
  );
}

/** How many questions the choices would change. */
export function changeCount(
  rows: readonly ReviewRow[],
  choices: Record<string, RowChoice>
) {
  return rows.filter((row) => {
    const choice = choices[reviewKey(row)];
    return (
      choice &&
      ((choice.keep && isApplicable(row)) ||
        (choice.usePoints && pointsDiffer(row)))
    );
  }).length;
}

/** Thrown when the key is not what the review was made from. */
export class ImportOutOfDate extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ImportOutOfDate';
  }
}

/**
 * The edits that apply the kept rows to the key as it is now. A row is only
 * applied while the question still has the answers and points the review
 * showed: otherwise the key moved on and `ImportOutOfDate` is thrown, so
 * nothing newer is overwritten. A question that states its own total follows
 * its parts, once however many of them change.
 */
export function importEdits(
  qa: QAPreview,
  fields: readonly AnswerField[],
  rows: readonly ReviewRow[],
  choices: Record<string, RowChoice>
): QuestionEdit[] {
  const edits: QuestionEdit[] = [];
  const newPoints = new Map<string, number>();
  const parents = new Map<
    string,
    {
      version: string | null;
      parent: NonNullable<ReturnType<typeof findKeyItem>>['parent'];
    }
  >();
  for (const row of rows) {
    const choice = choices[reviewKey(row)];
    if (!choice) continue;
    const answers = choice.keep && isApplicable(row);
    const points = choice.usePoints && pointsDiffer(row);
    if (!answers && !points) continue;
    const version = row.version ?? null;
    const found = findKeyItem(qa, row.question_id, version);
    const field = fields.find(
      (item) =>
        item.question_id === row.question_id &&
        (item.version ?? null) === version
    );
    if (
      !found ||
      !field ||
      !sameList(field.answers, row.before_answers) ||
      field.points !== row.before_points
    )
      throw new ImportOutOfDate(
        `Question ${row.label} changed since the file was read.`
      );
    let edit: QuestionEdit | null = answers
      ? answersEdit(found, field, version, row.after_answers)
      : null;
    edit ??= questionDraft(found.item, version ?? '');
    if (answers && row.rubric?.length)
      edit = { ...edit, rubric: row.rubric as RubricItem[] };
    if (points) {
      const wanted = row.file_points as number;
      edit = {
        ...edit,
        points: wanted,
        rubric:
          answers && row.rubric?.length
            ? edit.rubric
            : rescaleRubric(edit.rubric, field.points, wanted),
      };
      newPoints.set(`${version ?? ''}/${found.item.id}`, wanted);
      if (found.parent?.points)
        parents.set(`${version ?? ''}/${found.parent.id}`, {
          version,
          parent: found.parent,
        });
    }
    edits.push(edit);
  }
  for (const { version, parent } of parents.values()) {
    if (!parent) continue;
    const total = (parent.subquestions ?? []).reduce(
      (sum, part) =>
        sum + (newPoints.get(`${version ?? ''}/${part.id}`) ?? part.points),
      0
    );
    edits.push({ ...questionDraft(parent, version ?? ''), points: total });
  }
  return edits;
}
