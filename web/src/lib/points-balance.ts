import type { BalanceQuestion, BalancePointsResult } from '@/api/course-points';
import type { QAPreview, QuestionEdit } from '@/api/queries';
import { rescaleRubric } from './rubric-points';

type Question = QAPreview['document']['questions'][number];

/** What a question is worth: its parts' points when it has parts. */
export function questionTotal(question: Question): number {
  const parts = question.subquestions ?? [];
  return parts.length
    ? parts.reduce((sum, part) => sum + part.points, 0)
    : question.points;
}

/** What one version of the assignment is worth. */
export function versionTotal(questions: Question[]): number {
  return questions.reduce((sum, question) => sum + questionTotal(question), 0);
}

/** The request body's questions, in the editor's order. */
export function balanceRequest(
  questions: Question[],
  pinned: ReadonlySet<number>
): BalanceQuestion[] {
  return questions.map((question) => ({
    points: question.points,
    parts: (question.subquestions ?? []).map((part) => part.points),
    pinned: pinned.has(question.source_line!),
  }));
}

/** Points and rubric of a question or part before a balance, for undo. */
export type PointsSnapshot = Record<
  number,
  Pick<QuestionEdit, 'points' | 'rubric'>
>;

/**
 * The edits that give each question its balanced points, with each rubric
 * rescaled, and what to restore on undo. A question with parts gets the new
 * points on its parts; its own total follows when it states one.
 */
export function balancedEdits(
  questions: Question[],
  result: BalancePointsResult,
  editFor: (question: Question) => QuestionEdit
): { edits: QuestionEdit[]; before: PointsSnapshot } {
  const edits: QuestionEdit[] = [];
  const before: PointsSnapshot = {};
  function set(question: Question, points: number) {
    const edit = editFor(question);
    if (edit.points === points) return;
    before[edit.source_line] = { points: edit.points, rubric: edit.rubric };
    edits.push({
      ...edit,
      points,
      rubric: rescaleRubric(edit.rubric, edit.points, points),
    });
  }
  questions.forEach((question, index) => {
    const balanced = result.questions[index];
    if (!balanced) return;
    const parts = question.subquestions ?? [];
    if (!parts.length) {
      set(question, balanced.points);
      return;
    }
    parts.forEach((part, partIndex) => {
      const points = balanced.parts[partIndex];
      if (points !== undefined) set(part, points);
    });
    if (question.points) set(question, balanced.points);
  });
  return { edits, before };
}

/** The undo of `balancedEdits`: each changed question's points and rubric
 * as they were, keeping any other change made since. */
export function undoBalance(
  before: PointsSnapshot,
  current: (line: number) => QuestionEdit | undefined
): QuestionEdit[] {
  return Object.entries(before).flatMap(([line, saved]) => {
    const edit = current(Number(line));
    return edit ? [{ ...edit, ...saved }] : [];
  });
}
