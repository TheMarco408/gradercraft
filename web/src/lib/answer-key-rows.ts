/**
 * Reading an answer key question by question: finding one, listing them for
 * "Add standard rubrics", applying imported answers and valuing rubric items.
 */
import type {
  AnswerField,
  QAPreview,
  QuestionEdit,
  RubricItem,
} from '@/api/queries';
import type { Credit } from '@/lib/grading';
import { questionDraft } from '@/lib/question-draft';

type Question = QAPreview['document']['questions'][number];
type Part = NonNullable<Question['subquestions']>[number];

/** A question or part found in the answer key, and the question it belongs to. */
export type KeyItem = {
  item: Question | Part;
  /** Set when `item` is a part. */
  parent: Question | null;
  /** True for a question graded by its parts: it has no rubric of its own. */
  hasParts: boolean;
};

/** The question or part with this id in one version of the key; null when it is gone. */
export function findKeyItem(
  { document }: QAPreview,
  questionId: string,
  version: string | null
): KeyItem | null {
  const questions =
    version && document.version_questions?.[version]
      ? document.version_questions[version]
      : document.questions;
  for (const question of questions ?? []) {
    if (question.id === questionId)
      return {
        item: question,
        parent: null,
        hasParts: Boolean(question.subquestions?.length),
      };
    for (const part of question.subquestions ?? [])
      if (part.id === questionId)
        return { item: part, parent: question, hasParts: false };
  }
  return null;
}

/** A gradable question or part. */
export type KeyRow = {
  /** Unique across versions. */
  key: string;
  questionId: string;
  version: string | null;
  /** "1", "3a", "B · 2": what the question is called on the page. */
  number: string;
  points: number;
  choices: AnswerField['choices'];
  answers: string[];
  rubric: RubricItem[];
};

export function rowKey(questionId: string, version: string | null) {
  return `${version ?? ''}/${questionId}`;
}

/** Every gradable question and part, in the order of the answer key. */
export function keyRows(qa: QAPreview, fields: AnswerField[]): KeyRow[] {
  return fields.map((field) => {
    const found = findKeyItem(qa, field.question_id, field.version ?? null);
    return {
      key: rowKey(field.question_id, field.version ?? null),
      questionId: field.question_id,
      version: field.version ?? null,
      number: field.label,
      points: field.points,
      choices: field.choices,
      answers: field.answers,
      rubric: found?.item.rubric ?? [],
    };
  });
}

/** Answers as they are stored: trimmed, no blanks, capital letters for choices. */
export function cleanAnswers(
  values: readonly string[],
  multipleChoice: boolean
): string[] {
  const kept = values.map((value) => value.trim()).filter(Boolean);
  return multipleChoice ? kept.map((value) => value.toUpperCase()) : kept;
}

export const sameList = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((value, index) => value === b[index]);

/** The edit that gives a question or part these answers; the same shape the
 * visual editor sends, so the server saves it the same way. */
export function answersEdit(
  { item }: KeyItem,
  field: AnswerField,
  version: string | null,
  answers: readonly string[]
): QuestionEdit | null {
  const wanted = cleanAnswers(answers, field.choices.length > 0);
  const edit = questionDraft(item, version ?? '');
  if (!field.choices.length) return { ...edit, answers: wanted };
  // A drafted key keeps its options as lines of the question's text; the
  // first correct answer turns them into real choices.
  const inPrompt = !item.choices?.length;
  if (inPrompt && !wanted.length) return null;
  return {
    ...edit,
    answers: [],
    correct_choice_labels: wanted,
    ...(inPrompt
      ? {
          prompt: field.prompt,
          choices: field.choices.map(({ label, text }) => ({ label, text })),
        }
      : {}),
  };
}

const EPSILON = 1e-6;

/** An item's points. One split into criteria is worth their sum, except that a
 * group with one choice counts only its largest criterion. */
export function worth(item: RubricItem): number {
  if (item.points_delta != null) return item.points_delta;
  const parts = (item.subitems ?? []).map(worth);
  return item.pick_one
    ? parts.reduce(
        (most, part) => (Math.abs(part) > Math.abs(most) ? part : most),
        0
      )
    : parts.reduce((sum, part) => sum + part, 0);
}

/** How much an item of this rubric is worth, for the Modern style's colors
 * (the same bands as `rubricItemCredit` in the grade panel). */
export function itemCredit(
  rubric: readonly RubricItem[],
  points: number,
  item: RubricItem
): Credit {
  if (item.label === 'Bonus') return 'bonus';
  const delta = worth(item);
  const base = rubric.filter((other) => other.label !== 'Bonus');
  const positive =
    base.some((other) => worth(other) > EPSILON) &&
    !base.some((other) => worth(other) < -EPSILON);
  const earned = positive ? delta : points + delta;
  if (points <= EPSILON) return earned > EPSILON ? 'full' : 'none';
  if (earned >= points - EPSILON) return 'full';
  if (earned <= EPSILON) return 'none';
  return 'partial';
}
