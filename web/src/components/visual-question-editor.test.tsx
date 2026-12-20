// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { QuestionEdit } from '@/api/queries';
import { VisualQuestionEditor } from './visual-question-editor';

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

function render(edit: QuestionEdit) {
  latest = edit;
  act(() =>
    root.render(
      <VisualQuestionEditor
        edit={edit}
        label="Question 1"
        dragHandle={null}
        compact={false}
        deferOffscreen={false}
        disabled={false}
        onChange={(next) => {
          latest = next;
          render(next);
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
