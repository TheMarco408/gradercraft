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

it('keeps groups of criteria whole while other things change', () => {
  const group = {
    label: 'Syntax',
    group: true,
    pick_one: true,
    points_delta: null,
    subitems: [
      { label: 'Semicolon', points_delta: -1, subitems: [] },
      { label: 'Return', points_delta: -2, subitems: [] },
    ],
  };
  render(
    deduct({
      label: 'Partially Correct',
      points_delta: null,
      subitems: [group, { label: 'Style', points_delta: -1, subitems: [] }],
    })
  );
  expect(container.textContent).toContain('-3 pts total');

  click('Award from 0');
  expect(latest[1].subitems?.[0]).toMatchObject({
    label: 'Syntax',
    group: true,
    pick_one: true,
    points_delta: null,
    subitems: [{ points_delta: 1 }, { points_delta: 2 }],
  });
  // Left alone, it stays a group and is not turned into a plain item.
  click('Remove Style');
  expect(latest[1].subitems).toHaveLength(1);
  expect(latest[1].subitems?.[0]).toMatchObject({ group: true });
});

const partial = (extra: Partial<Rubric[number]> = {}): Rubric[number] => ({
  label: 'Partially Correct',
  points_delta: -2,
  default_comment: 'Half way',
  subitems: [],
  ...extra,
});

const type = (label: string, value: string) => {
  const input = container.querySelector<HTMLInputElement>(
    `[aria-label="${label}"]`
  )!;
  const set = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    'value'
  )!.set!;
  act(() => {
    set.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
};

it('offers no feedback box on an item once it is split', () => {
  render(deduct(partial()));
  const boxes = () =>
    [...container.querySelectorAll('label')].filter(
      (label) =>
        label.querySelector('textarea') &&
        label.textContent?.startsWith('Feedback for Partially Correct')
    ).length;
  expect(boxes()).toBe(1);
  click('Split into criteria');
  expect(boxes()).toBe(0);
  // The feedback is not lost: it went to the first criterion.
  expect(latest[1].default_comment).toBeNull();
  expect(latest[1].subitems?.[0].default_comment).toBe('Half way');
});

it('keeps hidden feedback in sight until it is moved or removed', () => {
  render(
    deduct(
      partial({
        points_delta: null,
        default_comment: 'Old note',
        subitems: [
          { label: 'Units', points_delta: -1, subitems: [] },
          { label: 'Sign', points_delta: -1, subitems: [] },
        ],
      })
    )
  );
  expect(container.textContent).toContain('Graders don’t see feedback');
  expect(container.textContent).toContain('Old note');
  click('Move to the first criterion');
  expect(latest[1].default_comment).toBeNull();
  expect(latest[1].subitems?.[0].default_comment).toBe('Old note');
  expect(container.textContent).not.toContain('Graders don’t see feedback');
});

it('adds a group, names it and sets it to one choice', () => {
  render(deduct(partial()));
  click('Add group');
  type('Name of group 1', 'Logic');
  click('Choose one');
  expect(latest[1]).toMatchObject({
    points_delta: null,
    default_comment: null,
    subitems: [
      {
        label: 'Logic',
        group: true,
        pick_one: true,
        // The value and feedback the item had are now this criterion's.
        subitems: [{ points_delta: -2, default_comment: 'Half way' }],
      },
    ],
  });
  click('Choose any');
  expect(latest[1].subitems?.[0]).not.toHaveProperty('pick_one');
  click('Add criterion to Logic');
  expect(latest[1].subitems?.[0].subitems).toHaveLength(2);
});

it('keeps the criteria of a removed group', () => {
  render(
    deduct(
      partial({
        points_delta: null,
        default_comment: null,
        subitems: [
          {
            label: 'Syntax',
            group: true,
            points_delta: null,
            subitems: [
              { label: 'Semicolon', points_delta: -1, subitems: [] },
              { label: 'Return', points_delta: -2, subitems: [] },
            ],
          },
          { label: 'Style', points_delta: -1, subitems: [] },
        ],
      })
    )
  );
  click('Remove group Syntax');
  expect(latest[1].subitems?.map((each) => each.label)).toEqual([
    'Semicolon',
    'Return',
    'Style',
  ]);
  expect(container.textContent).toContain('Its criteria are kept.');
});

it('offers groups only under Partially Correct', () => {
  render(
    deduct(partial()).concat({
      label: 'Bonus',
      subitems: [{ label: 'Extra', points_delta: 1, subitems: [] }],
    })
  );
  const add = [...container.querySelectorAll('button')].filter(
    (button) => button.textContent === 'Add group'
  );
  expect(add).toHaveLength(1);
});
