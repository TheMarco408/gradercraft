// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { QuestionEdit } from '@/api/queries';
import { RubricEditor } from './rubric-editor';

type Rubric = QuestionEdit['rubric'];

let root: Root;
let container: HTMLDivElement;
let latest: Rubric;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

function render(rubric: Rubric, points = 5) {
  latest = rubric;
  act(() =>
    root.render(
      <RubricEditor
        rubric={rubric}
        points={points}
        disabled={false}
        onChange={(next) => {
          latest = next;
        }}
      />
    )
  );
}

const click = (label: string) => {
  const button = [...container.querySelectorAll('button')].find(
    (each) =>
      each.getAttribute('aria-label') === label ||
      each.textContent?.trim() === label
  );
  if (!button) throw new Error(`no button ${label}`);
  act(() => button.click());
};

const deduct = (partial: Rubric[number]): Rubric => [
  { label: 'Correct', points_delta: 0, default_comment: '', subitems: [] },
  partial,
  { label: 'Incorrect', points_delta: -5, default_comment: '', subitems: [] },
];

it('splits and removes a criterion back to the original rubric', () => {
  render(
    deduct({
      label: 'Partially Correct',
      points_delta: -2,
      default_comment: 'Half way',
      subitems: [],
    })
  );

  click('Split into criteria');
  expect(latest[1].subitems?.map((each) => each.points_delta)).toEqual([-2, 0]);
  expect(container.textContent).not.toContain('must add up');

  click('Remove Criterion 2');
  expect(latest[1]).toMatchObject({
    label: 'Partially Correct',
    points_delta: -2,
    default_comment: 'Half way',
    subitems: [],
  });
});

it('notes, without refusing, criteria that take off more than the points', () => {
  render(
    deduct({
      label: 'Partially Correct',
      points_delta: null,
      default_comment: '',
      subitems: [
        { label: 'Units', points_delta: -3, default_comment: '', subitems: [] },
        { label: 'Sign', points_delta: -3, default_comment: '', subitems: [] },
      ],
    })
  );

  expect(container.textContent).toContain(
    'Together these can take off 6 pts; scores stop at 0.'
  );
  expect(container.querySelector('.text-destructive')).toBeNull();
});

it('says nothing when criteria stay within the points', () => {
  render(
    deduct({
      label: 'Partially Correct',
      points_delta: null,
      default_comment: '',
      subitems: [
        { label: 'Units', points_delta: -1, default_comment: '', subitems: [] },
        { label: 'Sign', points_delta: -1, default_comment: '', subitems: [] },
      ],
    })
  );

  expect(container.textContent).not.toContain('Together these');
});

it('new criteria are empty, with "Criterion N" as grey hint text', () => {
  render(
    deduct({
      label: 'Partially Correct',
      points_delta: -2,
      default_comment: '',
      subitems: [],
    })
  );

  click('Split into criteria');
  expect(latest[1].subitems?.map((each) => each.label)).toEqual(['', '']);
  const hints = [...container.querySelectorAll('input')]
    .map((input) => input.getAttribute('placeholder'))
    .filter((hint) => hint?.startsWith('Criterion'));
  expect(hints).toEqual(['Criterion 1', 'Criterion 2']);
  // Buttons still say which criterion they act on.
  click('Remove Criterion 2');
  expect(latest[1].points_delta).toBe(-2);
});
