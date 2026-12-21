// @vitest-environment happy-dom
/** Checks that only instructors are offered "Remove version", which erases a version's questions, rubric and boxes. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { AssignmentOutline } from '@/api/outline';
import { OutlineVersions } from './outline-versions';

const state = vi.hoisted(() => ({
  auth: { enabled: false } as { enabled: boolean; role?: string },
}));

vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => state.auth },
  isInstructor: (auth?: { enabled: boolean; role?: string }) =>
    Boolean(auth && (!auth.enabled || auth.role === 'instructor')),
}));

const outline = {
  version: 'A',
  versions: ['A', 'B'],
  versions_with_regions: ['A', 'B'],
  lock: null,
} as unknown as AssignmentOutline;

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
        <OutlineVersions
          assignmentId="a1"
          outline={outline}
          dirty={false}
          onVersion={async () => undefined}
          onBusyChange={() => undefined}
        />
      </QueryClientProvider>
    )
  );
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

const remove = () => container.querySelector('[aria-label="Remove version A"]');

it('offers Remove version to an instructor', async () => {
  state.auth = { enabled: true, role: 'instructor' };
  await show();
  expect(remove()).not.toBeNull();
});

it('hides Remove version from a grader', async () => {
  state.auth = { enabled: true, role: 'grader' };
  await show();
  expect(remove()).toBeNull();
});

const add = () =>
  [...container.querySelectorAll('button')].find((button) =>
    button.textContent?.includes('Add version')
  );

it('offers Add version to an instructor but not to a grader', async () => {
  state.auth = { enabled: true, role: 'instructor' };
  await show();
  expect(add()).toBeDefined();
  act(() => root.render(null));
  state.auth = { enabled: true, role: 'grader' };
  await show();
  expect(add()).toBeUndefined();
});
