// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { QAPreview } from '@/api/queries';
import { AnswerKeySheet } from './answer-key-sheet';

let root: Root;
let container: HTMLDivElement;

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

const key = (extra: object = {}) =>
  ({
    title: 'Quiz 1',
    date: 'March 3',
    instructions: 'Show your work.',
    heading: 'Lincoln School',
    questions: [
      {
        id: 'q1',
        prompt: 'What is 2+2?',
        points: 4,
        answers: ['4'],
        rubric: [
          {
            label: 'Partially Correct',
            subitems: [
              {
                label: 'Logic',
                group: true,
                pick_one: true,
                subitems: [{ label: 'Mostly right', points_delta: -1 }],
              },
            ],
          },
        ],
      },
      {
        id: 'q2',
        prompt: 'Pick one.',
        points: 1.5,
        choices: [
          { label: 'A', text: 'Yes' },
          { label: 'B', text: 'No' },
        ],
        correct_choice_labels: ['B'],
      },
      { id: 'q3', prompt: 'Explain.', points: 2, answers: [] },
    ],
    ...extra,
  }) as unknown as QAPreview['document'];

function render(document_: QAPreview['document'], version = '') {
  act(() =>
    root.render(<AnswerKeySheet document={document_} version={version} />)
  );
}

it('shows the title and date, answers, rubric points and the total', () => {
  render(key());
  const text = container.textContent!;
  expect(text).toContain('Quiz 1');
  expect(text).toContain('March 3');
  // Only the title and date head the key.
  expect(text).not.toContain('Show your work.');
  expect(text).not.toContain('Lincoln School');
  expect(text).not.toContain('Version');
  expect(text).toContain('Logicpick one');
  expect(text).toContain('Mostly right−1');
  expect(text).toContain('BNoCorrect');
  expect(text).toContain('No answer written');
  expect(text).toContain('Total: 7.5 points');
});

it('leaves out a date that is not printed', () => {
  render(key({ show_date: false }));
  expect(container.textContent).not.toContain('March 3');
});

it('shows the chosen version and names it', () => {
  render(
    key({
      versions: ['A', 'B'],
      version_questions: {
        A: [],
        B: [{ id: 'q1', prompt: 'Only in B', points: 1 }],
      },
    }),
    'B'
  );
  expect(container.textContent).toContain('Version B');
  expect(container.textContent).toContain('Only in B');
  expect(container.textContent).not.toContain('What is 2+2?');
});

it('keeps a copy for the printer only while it is shown', () => {
  render(key());
  expect(document.querySelectorAll('.gc-print-root')).toHaveLength(1);
  act(() => root.render(<p />));
  expect(document.querySelectorAll('.gc-print-root')).toHaveLength(0);
});
