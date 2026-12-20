// @vitest-environment happy-dom
/** The two layouts of the Grade page: what sits where, and what must survive switching. */
import { act, useState, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { AnswerView } from './answer-view';
import type { Answer, Question } from '@/api/queries';
import { setPreference, switchGradingLayout } from '@/stores/preferences';

vi.mock('./regrade-request', () => ({
  RegradeRequestBar: () => <p>regrade bar</p>,
}));
// A stand-in that holds typed text, as the real panel holds an unsaved grade.
vi.mock('./grade-panel', () => ({
  GradePanel: function Panel({ regrade }: { regrade: ReactNode }) {
    const [text, setText] = useState('');
    return (
      <>
        {regrade}
        <button onClick={() => setText('typed')}>type</button>
        <output>{text}</output>
      </>
    );
  },
}));

const question = {
  id: 'q1',
  prompt: 'What is 2 + 2?',
  possible_points: 2,
  expected_answers: ['4'],
  rubric: [],
} as unknown as Question;
const answer = {
  submission_id: 1,
  response_text: 'four',
  response_image_url: '/api/picture.png',
  response_image_width: 300,
  response_image_height: 100,
} as unknown as Answer;

let root: Root;
let container: HTMLDivElement;

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  setPreference('gradingLayout', 'side');
  container = document.createElement('div');
  root = createRoot(container);
  await act(async () =>
    root.render(
      <AnswerView
        assignmentId="a"
        navigating={false}
        onNext={undefined}
        submissionId={1}
        question={question}
        answer={answer}
        header={<p>question picker</p>}
      />
    )
  );
});
afterEach(async () => {
  await act(async () => root.unmount());
});

const grading = () => container.querySelector('aside')!.textContent;

it('moves the question picker and the regrade button beside the question', async () => {
  expect(grading()).toContain('question picker');
  expect(grading()).toContain('regrade bar');

  await act(async () => switchGradingLayout());
  expect(grading()).not.toContain('question picker');
  expect(grading()).not.toContain('regrade bar');
  const count = (text: string) => container.textContent!.split(text).length - 1;
  expect(count('question picker')).toBe(1);
  expect(count('regrade bar')).toBe(1);

  await act(async () => switchGradingLayout());
  expect(grading()).toContain('regrade bar');
});

it('keeps unsaved grading and the picture when the layout changes', async () => {
  const picture = container.querySelector('img');
  expect(picture).not.toBeNull();
  await act(async () =>
    [...container.querySelectorAll('button')]
      .find((item) => item.textContent === 'type')!
      .click()
  );
  await act(async () => switchGradingLayout());
  expect(container.querySelector('output')!.textContent).toBe('typed');
  // The same element, so its zoom and rotation are kept too.
  expect(container.querySelector('img')).toBe(picture);
});
