// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { QuestionEdit } from '@/api/queries';
import {
  VisualQuestionEditor,
  type EditorView,
} from './visual-question-editor';

let root: Root;
let container: HTMLDivElement;
let latest: QuestionEdit;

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

const blank: QuestionEdit = {
  source_line: -1,
  prompt: '',
  points: 10,
  answers: [],
  rubric: [],
  choices: [],
  correct_choice_labels: [],
  version: null,
  remove: false,
  images: [],
  code: null,
  answer_images: [],
  answer_code: null,
  space: 'auto',
  new_page: false,
  from_parent: false,
};

function render(edit: QuestionEdit, view?: EditorView) {
  latest = edit;
  act(() =>
    root.render(
      <VisualQuestionEditor
        edit={edit}
        view={view}
        label="Question 1"
        dragHandle={null}
        compact={false}
        deferOffscreen={false}
        disabled={false}
        onChange={(next) => {
          latest = next;
          render(next, view);
        }}
      />
    )
  );
}

function type(field: HTMLTextAreaElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLTextAreaElement.prototype,
    'value'
  )!.set!;
  act(() => {
    setter.call(field, value);
    field.dispatchEvent(new Event('input', { bubbles: true }));
  });
}

const answerFields = () => [
  ...container.querySelectorAll<HTMLTextAreaElement>(
    'textarea[placeholder="Expected answer"]'
  ),
];
const buttonNamed = (name: string) =>
  [...container.querySelectorAll('button')].find(
    (each) =>
      each.getAttribute('aria-label') === name ||
      each.textContent?.trim() === name
  );

it('a new question starts empty, with grey placeholders to type over', () => {
  render(blank);

  const prompt = container.querySelector<HTMLTextAreaElement>(
    'textarea[placeholder="What should students answer?"], input[placeholder="What should students answer?"]'
  );
  expect(prompt?.value).toBe('');
  expect(answerFields()).toHaveLength(1);
  expect(answerFields()[0].value).toBe('');
  expect(buttonNamed('Remove expected answer')).toBeUndefined();
  expect(buttonNamed('Add another answer')).toBeUndefined();

  type(answerFields()[0], 'x = 2');
  expect(latest.answers).toEqual(['x = 2']);
  expect(buttonNamed('Remove expected answer')).toBeDefined();
  expect(buttonNamed('Add another answer')).toBeDefined();

  act(() => buttonNamed('Remove expected answer')!.click());
  expect(latest.answers).toEqual([]);
  expect(answerFields()).toHaveLength(1);
  expect(answerFields()[0].value).toBe('');
});

it('multiple choice starts with empty choices showing grey hint text', () => {
  render(blank);
  act(() => buttonNamed('Multiple choice')!.click());
  expect(latest.choices).toEqual([
    { label: 'A', text: '' },
    { label: 'B', text: '' },
  ]);
  // The teacher says which one is correct, never the program.
  expect(latest.correct_choice_labels).toEqual([]);
  expect(container.textContent).toContain('No correct choice yet');
  const choice = container.querySelector<HTMLInputElement>(
    'input[placeholder="Choice A"]'
  );
  expect(choice?.value).toBe('');

  act(() => buttonNamed('Add choice')!.click());
  expect(latest.choices?.[2]).toEqual({ label: 'C', text: '' });
});

it('every question has a Delete button in sight, and can show a notice', () => {
  const onRemove = vi.fn();
  act(() =>
    root.render(
      <VisualQuestionEditor
        edit={blank}
        label="Question 2"
        dragHandle={null}
        compact={false}
        deferOffscreen={false}
        disabled={false}
        notice="No answer box yet: draw it on the Outline page after saving."
        onChange={() => {}}
        onRemove={onRemove}
      />
    )
  );
  act(() => buttonNamed('Delete Question 2')!.click());
  expect(onRemove).toHaveBeenCalledOnce();
  expect(container.textContent).toContain('No answer box yet');
});

const colors: QuestionEdit = {
  ...blank,
  prompt: 'Which color?',
  choices: [
    { label: 'A', text: 'red' },
    { label: 'B', text: 'blue' },
    { label: 'C', text: '' },
  ],
  correct_choice_labels: ['B'],
  rubric: [{ label: 'Correct', points_delta: 0 }],
};
const dialogButton = (name: string) =>
  [
    ...document.body.querySelectorAll<HTMLButtonElement>(
      '[role="alertdialog"] button'
    ),
  ].find((each) => each.textContent === name)!;
function count(value: string) {
  const field = container.querySelector('select')!;
  act(() => {
    field.value = value;
    field.dispatchEvent(new Event('change', { bubbles: true }));
  });
}

it('Questions shows no answers or rubric, and drops neither', () => {
  render(colors, 'questions');
  expect(container.querySelector('[role="checkbox"]')).toBeNull();
  expect(container.textContent).not.toMatch(/correct|rubric/i);
  expect(container.querySelector('[data-rubric-list]')).toBeNull();
  const prompt = container.querySelector('textarea')!;
  type(prompt, 'Which colour?');
  expect(latest).toEqual({ ...colors, prompt: 'Which colour?' });

  render({ ...blank, answers: ['42'] }, 'questions');
  expect(answerFields()).toHaveLength(0);
});

it('Answers & rubric shows the wording to read, not to change', () => {
  render(colors, 'answers');
  expect(container.textContent).toContain('Which color?');
  expect(container.textContent).toContain('10 points');
  expect(buttonNamed('Written')).toBeUndefined();
  expect(buttonNamed('Add choice')).toBeUndefined();
  expect(container.querySelector('select')).toBeNull();
  // The field behind the box: happy-dom sends a click on the box itself twice.
  const box = container.querySelector<HTMLInputElement>(
    'input[type="checkbox"]'
  )!;
  act(() => box.click());
  expect(latest).toEqual({ ...colors, correct_choice_labels: ['B', 'A'] });
});

it('asks before the number of choices deletes text', () => {
  render(colors, 'questions');
  // Choice C is empty: nothing to ask about.
  count('2');
  expect(latest.choices).toHaveLength(2);
  count('4');
  expect(latest.choices?.map((choice) => choice.text)).toEqual([
    'red',
    'blue',
    '',
    '',
  ]);
  act(() => buttonNamed('Remove choice B')!.click());
  expect(latest.choices).toHaveLength(4);
  act(() => dialogButton('Keep it').click());
  expect(latest.choices).toHaveLength(4);
  act(() => buttonNamed('Remove choice B')!.click());
  act(() => dialogButton('Delete and change').click());
  expect(latest.choices).toHaveLength(3);
  expect(latest.correct_choice_labels).toEqual([]);
});

it('asks before a written answer kept on the other page is deleted', () => {
  render({ ...blank, answers: ['42'] }, 'questions');
  act(() => buttonNamed('Select all that apply')!.click());
  expect(latest.answers).toEqual(['42']);
  act(() => dialogButton('Delete and change').click());
  expect(latest).toMatchObject({ answers: [], select_all: true });
});
