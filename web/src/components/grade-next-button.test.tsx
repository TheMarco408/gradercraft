// @vitest-environment happy-dom
/** The Grade page's main button: Confirm & next on an AI grade nobody
 * reviewed, and its usual label on every other answer. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Answer } from '@/api/queries';
import { GradeNextButton } from './grade-next-button';

let root: Root;
let container: HTMLDivElement;
const onNextUngraded = vi.fn();
const onConfirmAndNext = vi.fn();

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  onNextUngraded.mockReset();
  onConfirmAndNext.mockReset();
  container = document.createElement('div');
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
});

/** Show the button for an answer whose comment is `analysis`. */
async function show(analysis: string) {
  const answer = { analysis, points_awarded: 2 } as Answer;
  await act(async () =>
    root.render(
      <GradeNextButton
        answer={answer}
        navigating={false}
        onNextUngraded={onNextUngraded}
        onNextQuestion={undefined}
        onConfirmAndNext={onConfirmAndNext}
      />
    )
  );
  return container.querySelector('button')!;
}

it('reads Confirm & next on an unreviewed AI grade and runs save-and-next', async () => {
  const button = await show('[AI · 90% · m (service)] Right.');
  expect(button.textContent).toContain('Confirm & next');
  await act(async () => button.click());
  expect(onConfirmAndNext).toHaveBeenCalledTimes(1);
  expect(onNextUngraded).not.toHaveBeenCalled();
});

it.each([
  ['a person’s grade', 'Well argued.'],
  ['a confirmed AI grade', '[AI · 90% · m · confirmed] Right.'],
  ['a changed AI grade', '[AI · 90% · m · overridden] Right.'],
])('keeps its usual label on %s', async (_, analysis) => {
  const button = await show(analysis);
  expect(button.textContent).toContain('Next ungraded');
  expect(button.textContent).not.toContain('Confirm');
  await act(async () => button.click());
  expect(onNextUngraded).toHaveBeenCalledTimes(1);
  expect(onConfirmAndNext).not.toHaveBeenCalled();
});
