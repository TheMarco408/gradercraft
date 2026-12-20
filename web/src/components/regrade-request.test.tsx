// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { RegradeRequestBar } from './regrade-request';
import {
  closeRegradeRequest,
  recordRegradeRequest,
} from '@/api/regrade-requests';

let requests: unknown[];

vi.mock('@/api/regrade-requests', () => ({
  regradeRequestsQuery: () => ({
    queryKey: ['regrades'],
    queryFn: async () => requests,
  }),
  regradeInvalidations: () => [['regrades']],
  recordRegradeRequest: vi.fn(),
  closeRegradeRequest: vi.fn(),
}));

let root: Root;
let container: HTMLDivElement;

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

async function render() {
  await act(async () =>
    root.render(
      <QueryClientProvider
        client={
          new QueryClient({ defaultOptions: { queries: { retry: false } } })
        }
      >
        <RegradeRequestBar assignmentId="a" submissionId={3} questionId="q1" />
      </QueryClientProvider>
    )
  );
  await settle();
}

const button = (label: string) =>
  [...document.body.querySelectorAll('button')].find((item) =>
    item.textContent?.includes(label)
  );

async function type(text: string) {
  await act(async () => {
    const area = document.body.querySelector('textarea')!;
    Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      'value'
    )!.set!.call(area, text);
    area.dispatchEvent(new Event('input', { bubbles: true }));
  });
}

const open = {
  id: 7,
  assignment_id: 'a',
  submission_id: 3,
  question_id: 'q1',
  reason: 'I wrote the same thing',
  recorded_by: 'ana@example.edu',
  recorded_at: '2026-12-12T10:00:00+00:00',
  status: 'open',
  reply: '',
  closed_by: null,
  closed_at: null,
};

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(recordRegradeRequest).mockReset();
  vi.mocked(closeRegradeRequest).mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  document.body.innerHTML = '';
});

it('records a request with the student reason', async () => {
  requests = [];
  vi.mocked(recordRegradeRequest).mockResolvedValue(open as never);
  await render();
  await act(async () => button('Record regrade request')!.click());
  expect(button('Record request')!.hasAttribute('disabled')).toBe(true);
  await type('I wrote the same thing');
  await act(async () => button('Record request')!.click());
  await settle();
  expect(recordRegradeRequest).toHaveBeenCalledWith(
    'a',
    3,
    'q1',
    'I wrote the same thing'
  );
});

it('shows the open request and resolves it with an optional reply', async () => {
  requests = [open, { ...open, id: 8, question_id: 'q2' }];
  vi.mocked(closeRegradeRequest).mockResolvedValue(open as never);
  await render();
  expect(document.body.textContent).toContain('I wrote the same thing');
  expect(document.body.textContent).toContain('by ana@example.edu');
  expect(button('Record regrade request')).toBeUndefined();
  await act(async () => button('Resolve')!.click());
  await act(async () => button('Resolve request')!.click());
  await settle();
  expect(closeRegradeRequest).toHaveBeenCalledWith('a', 7, 'resolve', '');
});

it('needs a reply to deny', async () => {
  requests = [open];
  vi.mocked(closeRegradeRequest).mockResolvedValue(open as never);
  await render();
  await act(async () => button('Deny')!.click());
  expect(button('Deny request')!.hasAttribute('disabled')).toBe(true);
  await type('Marked correctly');
  await act(async () => button('Deny request')!.click());
  await settle();
  expect(closeRegradeRequest).toHaveBeenCalledWith(
    'a',
    7,
    'deny',
    'Marked correctly'
  );
});
