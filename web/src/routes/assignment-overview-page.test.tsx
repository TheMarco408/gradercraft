// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import AssignmentOverviewPage from './assignment-overview-page';

const state = vi.hoisted(() => ({
  auth: { enabled: false } as { enabled: boolean; role?: string },
  qa: {
    document: {
      title: 'Quiz 1',
      questions: [{ id: 'q1', prompt: 'Sum?', points: 4, answers: ['4'] }],
    },
    warnings: [],
  },
}));
vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => state.auth },
  isInstructor: (who?: { enabled: boolean; role?: string }) =>
    Boolean(who && (!who.enabled || who.role === 'instructor')),
}));
vi.mock('@/api/queries', () => {
  const query = (name: string, value: unknown) => () => ({
    queryKey: [name],
    queryFn: async () => value,
  });
  return {
    assignmentQAQuery: query('qa', state.qa),
    assignmentSourceQuery: query('source', { qa_markdown: 'key' }),
    answerFieldsQuery: query('fields', []),
    keyCheckQuery: query('check', { errors: [], warnings: [], problems: [] }),
  };
});
vi.mock('@/components/assignment-editor', () => ({
  AssignmentEditor: () => <p>The editor</p>,
}));

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  state.auth = { enabled: false };
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

async function show() {
  const data = {
    assignment: { id: 'a1' },
    qa: state.qa,
    source: { qa_markdown: 'key' },
    scans: { batches: [] },
    submissions: [],
    outline: { versions_with_template: [] },
  } as unknown as Parameters<typeof AssignmentOverviewPage>[0]['data'];
  await act(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <AssignmentOverviewPage data={data} />
      </QueryClientProvider>
    )
  );
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

it('opens on the editor for someone who may change the key', async () => {
  await show();
  expect(container.textContent).toBe('The editor');
});

it('shows a grader the answer key to read and print', async () => {
  state.auth = { enabled: true, role: 'grader' };
  await show();
  expect(container.textContent).toContain(
    'Only instructors can change the answer key.'
  );
  expect(container.textContent).toContain('Sum?');
  expect(container.textContent).toContain('Total: 4 points');
  expect(container.textContent).not.toContain('The editor');
  expect(container.querySelector('input, textarea')).toBeNull();
});
