// @vitest-environment happy-dom
/** Checks that only instructors are offered "Delete scan", which erases a scan and its grades for good. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ScanBatch } from '@/api/scans';
import { ScanActions } from './scan-actions';

const state = vi.hoisted(() => ({
  auth: { enabled: false } as { enabled: boolean; role?: string },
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
  DropdownMenuTrigger: () => <button type="button">menu</button>,
  DropdownMenuContent: ({ children }: { children: React.ReactNode }) => (
    <div>{children}</div>
  ),
  DropdownMenuItem: ({ children }: { children: React.ReactNode }) => (
    <button type="button">{children}</button>
  ),
  DropdownMenuSeparator: () => <hr />,
}));

const batch = { id: 'b1', filename: 'class.pdf', status: 'ready' } as ScanBatch;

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

async function show() {
  act(() =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <ScanActions
          assignmentId="a1"
          batch={batch}
          disabled={false}
          onPendingChange={() => undefined}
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

it('offers Delete scan to an instructor', async () => {
  state.auth = { enabled: true, role: 'instructor' };
  await show();
  expect(labels()).toContain('Delete scan');
});

it('offers Delete scan when sign-in is off', async () => {
  await show();
  expect(labels()).toContain('Delete scan');
});

it('hides Delete scan from a grader but keeps Remove scan', async () => {
  state.auth = { enabled: true, role: 'grader' };
  await show();
  expect(labels()).not.toContain('Delete scan');
  expect(labels()).toContain('Remove scan');
  expect(container.textContent).not.toContain('permanently erases');
});
