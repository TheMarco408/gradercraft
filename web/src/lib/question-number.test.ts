import { expect, it } from 'vitest';
import { questionNumber } from './question-number';

it.each([
  ['q1', '1'],
  ['q12b', '12b'],
  ['Q3', '3'],
  ['4', '4'],
  ['quiz', 'quiz'],
])('shows question %s as %s', (id, shown) => {
  expect(questionNumber(id)).toBe(shown);
});
