// @vitest-environment happy-dom
/** Checks that only instructors are offered "Delete assignment", which erases the assignment, its scans and its grades for good. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Assignment } from '@/api/queries';
import { AssignmentActions } from './assignment-actions';

const state = vi.hoisted(() => ({
  auth: { enabled: false } as { enabled: boolean; role?: string },
}));

vi.mock('@tanstack/react-router', () => ({
  useRouter: () => ({
    navigate: async () => undefined,
    options: { context: { queryClient: new QueryClient() } },
  }),
}));
vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => state.auth },
  isInstructor: (auth?: { enabled: boolean; role?: string }) =>
    Boolean(auth && (!auth.enabled || auth.role === 'instructor')),
}));
// The real menu only draws its items once opened; show them at once.
vi.mock('./ui/dropdown-menu', () => ({
  DropdownMenu: ({ children }: { children: React.ReactNode }) => (
    <div>{children}</div>
  ),
  DropdownMenuTrigger: ({ children }: { children: React.ReactNode }) => (
    <button type="button">{children}</button>
  ),
  DropdownMenuContent: ({ children }: { children: React.ReactNode }) => (
    <div>{children}</div>
  ),
  DropdownMenuItem: ({ children }: { children: React.ReactNode }) => (
    <button type="button">{children}</button>
  ),
  DropdownMenuSeparator: () => <hr />,
}));

const assignment = { id: 'a1', title: 'Quiz 1' } as Assignment;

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
});

async function show(onReplace?: () => void) {
  act(() =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <AssignmentActions
          assignment={assignment}
          disabled={false}
          onReplace={onReplace}
          onDeleted={() => undefined}
        />
      </QueryClientProvider>
    )
  );
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

const labels = () =>
  [...container.querySelectorAll('button')].map((item) => item.textContent);

it('offers Delete assignment to an instructor', async () => {
  state.auth = { enabled: true, role: 'instructor' };
  await show();
  expect(labels()).toContain('Delete assignment…');
  expect(labels()).toContain('Download folder…');
});

it('hides Delete assignment from a grader', async () => {
  state.auth = { enabled: true, role: 'grader' };
  await show(() => undefined);
  expect(labels()).toContain('Replace answer key…');
  expect(labels()).not.toContain('Delete assignment…');
  expect(labels()).not.toContain('Download folder…');
});

it('shows a grader no menu when it would be empty', async () => {
  state.auth = { enabled: true, role: 'grader' };
  await show();
  expect(container.querySelector('button')).toBeNull();
});
