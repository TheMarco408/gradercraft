// @vitest-environment happy-dom
/** The instructor's list of students graders suggested for a paper. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  decideStudentSuggestion,
  type StudentSuggestion,
} from '@/api/student-suggestions';
import { StudentSuggestions } from './student-suggestions';

let waiting: StudentSuggestion[];

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children: React.ReactNode }) => <a>{children}</a>,
}));
vi.mock('@/api/student-suggestions', () => ({
  studentSuggestionsQuery: () => ({
    queryKey: ['suggestions'],
    queryFn: async () => waiting,
  }),
  suggestionInvalidations: () => [['suggestions']],
  decideStudentSuggestion: vi.fn(),
}));

const suggestion = (more: Partial<StudentSuggestion> = {}) =>
  ({
    id: 4,
    assignment_id: 'a',
    submission_id: 12,
    current_name: 'Ann Li',
    current_id: '7',
    student_name: 'Bo Diaz',
    student_id: '9',
    reason: 'The name is on page 2.',
    suggested_by: 'ta@example.edu',
    created: '2026-12-22T10:00:00+00:00',
    status: 'pending',
    decided_by: null,
    outdated: false,
    ...more,
  }) satisfies StudentSuggestion;

let root: Root;
let container: HTMLDivElement;

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

async function render() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <StudentSuggestions assignmentId="a" />
      </QueryClientProvider>
    )
  );
  await settle();
}

const button = (label: string) =>
  [...container.querySelectorAll('button')].find(
    (item) => item.textContent === label
  )!;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(decideStudentSuggestion).mockReset();
  container = document.body.appendChild(document.createElement('div'));
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('shows nothing while no suggestion is waiting', async () => {
  waiting = [];
  await render();
  expect(container.textContent).toBe('');
});

it('shows both students, the reason and who asked, and approves', async () => {
  waiting = [suggestion()];
  vi.mocked(decideStudentSuggestion).mockImplementation(async () => {
    waiting = [];
    return suggestion({ status: 'approved' });
  });
  await render();
  for (const text of [
    'Ann Li (7)',
    'Bo Diaz (9)',
    'The name is on page 2.',
    'ta@example.edu',
  ])
    expect(container.textContent).toContain(text);
  await act(async () => button('Approve').click());
  await settle();
  expect(decideStudentSuggestion).toHaveBeenCalledWith('a', 4, 'approve');
  expect(container.textContent).toBe('');
});

it('can only dismiss a suggestion whose paper changed since', async () => {
  waiting = [suggestion({ outdated: true, current_name: 'Cy Ray' })];
  await render();
  expect(container.textContent).toContain('cannot be approved');
  expect(button('Approve').disabled).toBe(true);
  vi.mocked(decideStudentSuggestion).mockRejectedValue(new Error('Gone'));
  await act(async () => button('Dismiss').click());
  await settle();
  expect(decideStudentSuggestion).toHaveBeenCalledWith('a', 4, 'dismiss');
  expect(container.querySelector('[role=alert]')?.textContent).toContain(
    'Gone'
  );
});
