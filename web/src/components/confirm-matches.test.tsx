// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { submissionsQuery, type Submission } from '@/api/queries';
import { setStudent } from '@/api/roster';
import { unconfirmed } from '@/lib/unconfirmed';
import { ConfirmMatches } from './confirm-matches';

vi.mock('@/api/roster', () => ({ setStudent: vi.fn() }));

const paper = (id: number, more: Partial<Submission> = {}) =>
  ({
    id,
    student_name: `Student ${id}`,
    student_id: `10${id}`,
    match_percent: 100,
    read_from_page: false,
    ...more,
  }) as Submission;

let container: HTMLDivElement;
let root: Root;
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.body.appendChild(document.createElement('div'));
  root = createRoot(container);
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.resetAllMocks();
});

it('knows which students nobody confirmed', () => {
  expect(unconfirmed(paper(1))).toBe(true);
  expect(
    unconfirmed(paper(1, { match_percent: null, read_from_page: true }))
  ).toBe(true);
  expect(unconfirmed(paper(1, { match_percent: null }))).toBe(false);
});

it('confirms each student shown and stops at a failure', async () => {
  const papers = [paper(1), paper(2), paper(3)];
  const client = new QueryClient();
  const key = submissionsQuery('a').queryKey;
  client.setQueryData(key, papers);
  const refreshed = vi.spyOn(client, 'invalidateQueries');
  vi.mocked(setStudent)
    .mockResolvedValueOnce(paper(1, { match_percent: null }))
    .mockRejectedValueOnce(new Error('Server gone'));
  act(() =>
    root.render(
      <QueryClientProvider client={client}>
        <ConfirmMatches
          assignmentId="a"
          submissions={papers}
          label="Confirm 3 matches"
        />
      </QueryClientProvider>
    )
  );
  const button = container.querySelector('button')!;
  expect(button.textContent).toBe('Confirm 3 matches');
  await act(async () => button.click());

  expect(vi.mocked(setStudent).mock.calls).toEqual([
    ['a', 1, { student_name: 'Student 1', student_id: '101' }],
    ['a', 2, { student_name: 'Student 2', student_id: '102' }],
  ]);
  expect(client.getQueryData(key)?.map(unconfirmed)).toEqual([
    false,
    true,
    true,
  ]);
  expect(container.querySelector('[role=alert]')?.textContent).toContain(
    'Server gone'
  );
  expect(button.disabled).toBe(false);
  expect(refreshed).toHaveBeenCalledWith({
    queryKey: ['assignments', 'a', 'canvas', 'grades'],
  });
});
