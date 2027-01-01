/**
 * How students answer a question: in writing, by picking one choice, or by
 * picking every choice that applies. The question editor uses these helpers
 * to change the type and the number of choices, and to say what a change
 * would throw away before it happens.
 */
import type { AnswerField, QuestionEdit } from '@/api/queries';

export type AnswerType = 'written' | 'choice' | 'all';

/** Options still written in a question's text, and the text without them. */
export type WrittenChoices = Pick<AnswerField, 'prompt' | 'choices'>;

export const MIN_CHOICES = 2;
/** One choice for each letter of the alphabet. */
export const MAX_CHOICES = 26;

/** The letter of the choice at `index`, starting with A. */
export const choiceLabel = (index: number) => String.fromCharCode(65 + index);

type Choices = NonNullable<QuestionEdit['choices']>;
type Change = Partial<QuestionEdit>;

export function answerTypeOf(edit: QuestionEdit): AnswerType {
  if (!edit.choices?.length) return 'written';
  return edit.select_all ? 'all' : 'choice';
}

/** Whether a teacher wrote this choice. One left empty is saved with its own
 * name, "Choice A", which is not something to lose. */
const isWritten = ({ label, text }: Choices[number]) =>
  !!text.trim() && text.trim() !== `Choice ${label}`;

/** Whether the question has a written answer, a picture or code of one. */
const hasWrittenAnswer = (edit: QuestionEdit) =>
  edit.answers.some((answer) => answer.trim()) ||
  !!edit.answer_images?.length ||
  !!edit.answer_code?.text.trim();

/** The change that gives `edit` another answer type. New choices are empty and
 * none is correct: the teacher says which one, never the program. */
export function answerTypeChange(
  edit: QuestionEdit,
  type: AnswerType,
  written?: WrittenChoices
): Change {
  if (type === 'written')
    return {
      choices: [],
      correct_choice_labels: [],
      select_all: false,
      answers: [''],
    };
  const select_all = type === 'all';
  // Between the two kinds of choices, only the kind changes.
  if (edit.choices?.length) return { select_all };
  if (written) {
    // The options move out of the text, and a typed letter ("B") stays marked
    // as the correct one.
    const typed = edit.answers.map((answer) => answer.trim().toUpperCase());
    return {
      prompt: written.prompt,
      choices: written.choices.map(({ label, text }) => ({ label, text })),
      correct_choice_labels: written.choices
        .map((choice) => choice.label)
        .filter((label) => typed.includes(label)),
      select_all,
      answers: [],
    };
  }
  return { ...choiceCountChange(edit, MIN_CHOICES), select_all, answers: [] };
}

/** The change that leaves `count` choices, added or removed at the end. */
export function choiceCountChange(edit: QuestionEdit, count: number): Change {
  const kept = (edit.choices ?? []).slice(0, count);
  while (kept.length < count)
    kept.push({ label: choiceLabel(kept.length), text: '' });
  const labels = kept.map((choice) => choice.label);
  return {
    choices: kept,
    correct_choice_labels: (edit.correct_choice_labels ?? []).filter((label) =>
      labels.includes(label)
    ),
  };
}

/** The change that takes out the choice at `index`. The later ones move up a
 * letter, and the correct ones stay correct under their new letters. */
export function removeChoiceChange(edit: QuestionEdit, index: number): Change {
  const correct = edit.correct_choice_labels ?? [];
  const kept = (edit.choices ?? []).filter((_, i) => i !== index);
  return {
    choices: kept.map((choice, i) => ({ ...choice, label: choiceLabel(i) })),
    correct_choice_labels: kept.flatMap((choice, i) =>
      correct.includes(choice.label) ? [choiceLabel(i)] : []
    ),
  };
}

const names = (choices: Choices) => {
  const labels = choices.map((choice) => choice.label);
  return labels.length === 1
    ? `choice ${labels[0]}`
    : `choices ${labels.slice(0, -1).join(', ')} and ${labels.at(-1)}`;
};

/** What removing these choices would lose, as a sentence for the teacher, or
 * null when they are empty and none is marked correct. */
export function choicesLost(edit: QuestionEdit, removed: Choices) {
  const correct = edit.correct_choice_labels ?? [];
  const filled = removed.filter(
    (choice) => isWritten(choice) || correct.includes(choice.label)
  );
  if (!filled.length) return null;
  return `This deletes ${names(filled)}, with ${filled.length === 1 ? 'its' : 'their'} text${filled.some((choice) => correct.includes(choice.label)) ? ' and the mark that says it is correct' : ''}.`;
}

/** What changing the answer type would lose, or null. */
export function typeLost(
  edit: QuestionEdit,
  type: AnswerType,
  written?: WrittenChoices
) {
  if (type === 'written') return choicesLost(edit, edit.choices ?? []);
  if (edit.choices?.length || !hasWrittenAnswer(edit)) return null;
  // Every typed answer is a letter of the options in the text: it is kept.
  const letters = written?.choices.map((choice) => choice.label) ?? [];
  if (
    written &&
    edit.answers.every((answer) =>
      ['', ...letters].includes(answer.trim().toUpperCase())
    )
  )
    return null;
  return 'This question has a written answer. A question with choices has none, so the answer is deleted.';
}
