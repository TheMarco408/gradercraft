/** Tests what changing a question's answer type and choices keeps and loses. */
import { expect, it } from 'vitest';
import type { QuestionEdit } from '@/api/queries';
import {
  answerTypeChange,
  answerTypeOf,
  choiceCountChange,
  choicesLost,
  removeChoiceChange,
  typeLost,
} from './answer-type';

const edit = (change: Partial<QuestionEdit> = {}): QuestionEdit => ({
  source_line: 1,
  prompt: 'Pick',
  points: 2,
  answers: [],
  rubric: [{ label: 'Correct', points_delta: 0 }],
  choices: [],
  correct_choice_labels: [],
  select_all: false,
  remove: false,
  from_parent: false,
  ...change,
});
const three = edit({
  choices: [
    { label: 'A', text: 'red' },
    { label: 'B', text: 'Choice B' },
    { label: 'C', text: '' },
  ],
  correct_choice_labels: ['A'],
});

it('gives new choices no correct answer', () => {
  for (const type of ['choice', 'all'] as const) {
    const next = { ...edit(), ...answerTypeChange(edit(), type) };
    expect(answerTypeOf(next)).toBe(type);
    expect(next.choices).toEqual([
      { label: 'A', text: '' },
      { label: 'B', text: '' },
    ]);
    expect(next.correct_choice_labels).toEqual([]);
  }
});

it('keeps choices and correct ones between the two kinds of choices', () => {
  expect(answerTypeChange(three, 'all')).toEqual({ select_all: true });
  expect(typeLost(three, 'all')).toBeNull();
});

it('adds and removes choices at the end', () => {
  const more = { ...three, ...choiceCountChange(three, 5) };
  expect(more.choices?.map((choice) => choice.label).join('')).toBe('ABCDE');
  expect(more.choices?.slice(0, 3)).toEqual(three.choices);
  expect(more.correct_choice_labels).toEqual(['A']);
  expect(choiceCountChange(three, 26).choices?.at(-1)?.label).toBe('Z');
  const last = { ...three, correct_choice_labels: ['A', 'C'] };
  expect(choiceCountChange(last, 2).correct_choice_labels).toEqual(['A']);
});

it('keeps the right choice correct when an earlier one is removed', () => {
  const change = removeChoiceChange(
    { ...three, correct_choice_labels: ['B'] },
    0
  );
  expect(change.correct_choice_labels).toEqual(['A']);
  expect(change.choices?.[0]).toEqual({ label: 'A', text: 'Choice B' });
});

it('says what would be lost, and nothing for empty choices', () => {
  const [a, b, c] = three.choices!;
  expect(choicesLost(three, [b, c])).toBeNull();
  expect(choicesLost(three, [a])).toContain('choice A');
  expect(
    choicesLost({ ...three, correct_choice_labels: ['C'] }, [c])
  ).toContain('correct');
  expect(typeLost(three, 'written')).toContain('choice A');
  expect(typeLost(edit(), 'choice')).toBeNull();
  expect(typeLost(edit({ answers: ['4'] }), 'choice')).toContain(
    'written answer'
  );
});

it('moves options out of the text, with a typed letter kept as correct', () => {
  const written = {
    prompt: 'Pick',
    choices: [
      { label: 'A', text: 'red' },
      { label: 'B', text: 'blue' },
    ],
  };
  const typed = edit({ prompt: 'Pick A) red B) blue', answers: ['b'] });
  expect(typeLost(typed, 'choice', written)).toBeNull();
  const change = answerTypeChange(typed, 'choice', written);
  expect(change.correct_choice_labels).toEqual(['B']);
  expect(change.prompt).toBe('Pick');
  expect(
    typeLost(edit({ answers: ['blue one'] }), 'choice', written)
  ).not.toBeNull();
});
