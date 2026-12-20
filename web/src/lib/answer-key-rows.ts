import type {
  AnswerField,
  KeyProblem,
  QAPreview,
  QuestionEdit,
  RubricItem,
} from '@/api/queries';
import type { Credit } from '@/lib/grading';
import { plainText } from '@/lib/rich-text';
import { questionDraft } from '@/lib/question-draft';
import { rescaleRubric } from '@/lib/rubric-points';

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

/** One line of the table: a gradable question or part. */
export type KeyRow = {
  /** Unique across versions. */
  key: string;
  questionId: string;
  version: string | null;
  /** "1", "3a", "B · 2": what the question is called on the page. */
  number: string;
  title: string;
  points: number;
  choices: AnswerField['choices'];
  answers: string[];
  rubric: RubricItem[];
  /** What `check_key` says about it. */
  problems: string[];
};

const TITLE_LENGTH = 80;

/** The first line of a prompt as printed, shortened. */
export function shortTitle(prompt: string): string {
  const text =
    plainText(prompt)
      .split('\n')
      .find((line) => line.trim()) ?? '';
  const line = text.replace(/\s+/g, ' ').trim();
  return line.length > TITLE_LENGTH
    ? `${line.slice(0, TITLE_LENGTH - 1).trimEnd()}…`
    : line;
}

export function rowKey(questionId: string, version: string | null) {
  return `${version ?? ''}/${questionId}`;
}

/** The table's rows, in the order of the answer key. */
export function keyRows(
  qa: QAPreview,
  fields: AnswerField[],
  problems: KeyProblem[]
): KeyRow[] {
  return fields.map((field) => {
    const found = findKeyItem(qa, field.question_id, field.version ?? null);
    const key = rowKey(field.question_id, field.version ?? null);
    return {
      key,
      questionId: field.question_id,
      version: field.version ?? null,
      number: field.label,
      title: shortTitle(field.prompt),
      points: field.points,
      choices: field.choices,
      answers: field.answers,
      rubric: found?.item.rubric ?? [],
      problems: problems
        .filter(
          (problem) =>
            rowKey(problem.question_id, problem.version ?? null) === key
        )
        .map((problem) => problem.message),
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

/** The edits that give a question or part these points, with its rubric
 * rescaled as in the visual editor. A question that states its own total
 * follows its parts. */
export function pointsEdits(
  { item, parent }: KeyItem,
  version: string | null,
  points: number
): QuestionEdit[] {
  const edit = questionDraft(item, version ?? '');
  const edits = [
    {
      ...edit,
      points,
      rubric: rescaleRubric(edit.rubric, edit.points, points),
    },
  ];
  if (parent?.points) {
    const total = (parent.subquestions ?? []).reduce(
      (sum, part) => sum + (part.id === item.id ? points : part.points),
      0
    );
    edits.push({ ...questionDraft(parent, version ?? ''), points: total });
  }
  return edits;
}

const EPSILON = 1e-6;

/** An item's points; an item split into criteria is worth their sum. */
const worth = (item: RubricItem): number =>
  item.points_delta ??
  (item.subitems ?? []).reduce((sum, child) => sum + worth(child), 0);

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
