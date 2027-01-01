/** Turns a question of the parsed answer key into the edit that would leave it
 * as it is, for the editors to change. */
import type { QAPreview, QuestionEdit } from '@/api/queries';

type Question = QAPreview['document']['questions'][number];
type Part = NonNullable<Question['subquestions']>[number];

/** A question or part as the edit the visual editor and the preview send. */
export function questionDraft(
  question: Question | Part,
  version: string
): QuestionEdit {
  return {
    source_line: question.source_line!,
    prompt: question.prompt,
    points: question.points,
    answers: question.answers ?? [],
    rubric: question.rubric ?? [],
    choices: question.choices ?? [],
    correct_choice_labels: question.correct_choice_labels?.length
      ? question.correct_choice_labels
      : question.correct_choice_label
        ? [question.correct_choice_label]
        : [],
    select_all: question.select_all ?? false,
    version: version || null,
    remove: false,
    images: question.images ?? [],
    code: question.code ?? null,
    answer_images: question.answer_images ?? [],
    answer_code: question.answer_code ?? null,
    // What the key says now, so editors show it; 'auto' means no size.
    space: question.space ?? 'auto',
    new_page: question.new_page ?? false,
    from_parent: false,
  };
}
