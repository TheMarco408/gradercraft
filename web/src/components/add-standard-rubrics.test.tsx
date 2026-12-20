// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it } from 'vitest';
import type { KeyRow } from '@/lib/answer-key-rows';
import { standardRubric, standardRubricFills } from '@/lib/standard-rubric';
import { StandardRubricPreview } from './add-standard-rubrics';

const row = (number: string, points: number, rubric: KeyRow['rubric'] = []) =>
  ({
    key: `/${number}`,
    questionId: number,
    version: null,
    number,
    title: '',
    points,
    choices: [],
    answers: [],
    rubric,
    problems: [],
  }) satisfies KeyRow;

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  (
    globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
  ).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

it('fills only questions without a rubric, scaled to their points', () => {
  const kept = standardRubric(4, 0.5).slice(0, 2);
  const fills = standardRubricFills(
    [row('1', 10), row('2', 4, kept), row('3a', 2.5), row('4', 0)],
    0.5
  );
  expect(fills.map((fill) => fill.row.number)).toEqual(['1', '3a']);
  expect(fills[0].rubric).toEqual(standardRubric(10, 0.5));
  expect(fills[1].rubric[2].points_delta).toBe(-2.5);
});

it('lists what will be added before anything is saved', () => {
  const fills = standardRubricFills([row('1', 10), row('3a', 2.5)], 0.5);
  act(() => root.render(<StandardRubricPreview fills={fills} />));
  const items = [...container.querySelectorAll('li')];
  expect(items).toHaveLength(2);
  expect(items[0].textContent).toContain('1');
  expect(items[0].textContent).toContain(
    'Correct (+0) · Partially Correct (-5) · Incorrect (-10)'
  );
  expect(items[1].textContent).toContain('2.5 points');
  expect(items[1].textContent).toContain('Incorrect (-2.5)');
});
