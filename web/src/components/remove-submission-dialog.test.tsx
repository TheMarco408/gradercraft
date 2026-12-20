// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { removeSubmission, type RemovalInfo } from '@/api/submission-removal';
import {
  RemoveSubmissionDialog,
  removalFacts,
} from './remove-submission-dialog';

let info: RemovalInfo;

vi.mock('@/api/submission-removal', () => ({
  removalInfoQuery: () => ({
    queryKey: ['removal'],
    queryFn: async () => info,
  }),
  removeSubmission: vi.fn(async () => ({})),
  removalInvalidations: () => [['submissions']],
}));

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  vi.mocked(removeSubmission).mockClear();
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  document.body.innerHTML = '';
});

const base: RemovalInfo = {
  submission_id: 4,
  student_name: 'Ana',
  student_id: '123',
  answers: 5,
  graded: 3,
  open_regrades: 0,
  sent_to_canvas: false,
  from_scan: true,
};

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

const button = (label: string) =>
  [...document.body.querySelectorAll('button')].find((item) =>
    item.textContent?.trim().startsWith(label)
  )!;

async function open() {
  await act(async () =>
    root.render(
      <QueryClientProvider
        client={
          new QueryClient({ defaultOptions: { queries: { retry: false } } })
        }
      >
        <RemoveSubmissionDialog assignmentId="a" submissionId={4} label="Ana" />
      </QueryClientProvider>
    )
  );
  await act(async () => button('Remove').click());
  await settle();
}

it('says in plain words what goes with a submission', () => {
  expect(removalFacts(base)).toEqual([
    '3 of 5 answers are graded. Undo brings the grades back.',
    'Its grade was not sent to Canvas.',
  ]);
  expect(
    removalFacts({
      ...base,
      answers: 1,
      graded: 0,
      open_regrades: 2,
      sent_to_canvas: true,
    })
  ).toEqual([
    '0 of 1 answer is graded.',
    '2 regrade requests are still open. They go with it.',
    'Its grade was already sent to Canvas. Removing it does not change Canvas.',
  ]);
});

it('shows the facts, sends the pages back to the scan and removes only when confirmed', async () => {
  info = { ...base, open_regrades: 1, sent_to_canvas: true };
  await open();
  const text = document.body.textContent ?? '';
  expect(text).toContain('Remove Ana?');
  expect(text).toContain('Its pages go back to the scan');
  expect(text).toContain('3 of 5 answers are graded');
  expect(text).toContain('1 regrade request is still open');
  expect(text).toContain('already sent to Canvas');
  expect(removeSubmission).not.toHaveBeenCalled();
  await act(async () => button('Remove submission').click());
  await settle();
  expect(removeSubmission).toHaveBeenCalledWith('a', 4);
});

it('says no pages go back for a submission that did not come from a scan', async () => {
  info = { ...base, from_scan: false };
  await open();
  expect(document.body.textContent).toContain('no pages go back');
  await act(async () => button('Cancel').click());
  expect(removeSubmission).not.toHaveBeenCalled();
});
