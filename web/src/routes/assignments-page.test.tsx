// @vitest-environment happy-dom
/** The assignments page: only an instructor is offered a way to create an assignment. */
import type { ReactNode } from 'react';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { AssignmentsList } from './assignments-page';

let auth: { enabled: boolean; role?: string };
const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});

vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => auth },
  isInstructor: (status?: { enabled: boolean; role?: string }) =>
    Boolean(status && (!status.enabled || status.role === 'instructor')),
}));
vi.mock('@/api/queries', () => ({
  assignmentSummariesQuery: {
    queryKey: ['assignment-summaries'],
    queryFn: async () => [],
  },
}));
vi.mock('@/router', () => ({ assignmentsRoute: { useLoaderData: () => [] } }));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children: ReactNode }) => <a href="/">{children}</a>,
  useMatchRoute: () => () => false,
  useRouter: () => ({
    options: { context: { queryClient } },
    invalidate: vi.fn(),
  }),
  useRouterState: () => false,
}));

let root: Root;
let container: HTMLDivElement;

async function render() {
  queryClient.clear();
  await act(async () =>
    root.render(
      <QueryClientProvider client={queryClient}>
        <AssignmentsList loaded={[]} />
      </QueryClientProvider>
    )
  );
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('offers an instructor Create assignment', async () => {
  auth = { enabled: true, role: 'instructor' };
  await render();
  expect(container.textContent).toContain('Create assignment');
  expect(container.textContent).toContain('Create an assignment from the PDF');
});

it('tells a grader with no assignments that an instructor sets them up', async () => {
  auth = { enabled: true, role: 'grader' };
  await render();
  expect(container.textContent).not.toContain('Create assignment');
  expect(container.textContent).toContain('An instructor sets up assignments');
});
