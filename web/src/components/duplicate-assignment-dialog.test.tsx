// @vitest-environment happy-dom
import { act, useState } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { duplicateAssignment } from '@/api/assignment-duplicate';
import {
  DuplicateAssignmentDialog,
  useDuplicableAssignment,
} from './duplicate-assignment-dialog';

const state = vi.hoisted(() => ({
  auth: { enabled: false } as { enabled: boolean; role?: string },
  summaries: [] as { id: string; title: string; submission_count: number }[],
  navigate: vi.fn(async () => undefined),
}));

vi.mock('@tanstack/react-router', () => ({
  useRouter: () => ({
    navigate: state.navigate,
    options: { context: { queryClient: new QueryClient() } },
  }),
}));
vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => state.auth },
  isInstructor: (auth?: { enabled: boolean; role?: string }) =>
    Boolean(auth && (!auth.enabled || auth.role === 'instructor')),
}));
vi.mock('@/api/queries', () => ({
  assignmentSummariesQuery: {
    queryKey: ['assignment-summaries'],
    queryFn: async () => state.summaries,
  },
}));
vi.mock('@/api/assignment-duplicate', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/api/assignment-duplicate')>()),
  duplicateAssignment: vi.fn(async () => ({ id: 'new-id', title: 'x' })),
}));

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  state.auth = { enabled: false };
  state.summaries = [{ id: 'a1', title: 'Quiz 1', submission_count: 3 }];
  state.navigate.mockClear();
  vi.mocked(duplicateAssignment).mockClear();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  document.body.innerHTML = '';
});

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

/** What the page does: an action when a copy is offered, then the dialog. */
function Screen() {
  const assignment = useDuplicableAssignment('a1');
  const [open, setOpen] = useState(false);
  if (!assignment) return null;
  return (
    <>
      <button onClick={() => setOpen(true)}>Duplicate as new assignment</button>
      <DuplicateAssignmentDialog
        assignment={assignment}
        open={open}
        onOpenChange={setOpen}
      />
    </>
  );
}

async function show() {
  act(() =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <Screen />
      </QueryClientProvider>
    )
  );
  await settle();
}

const trigger = () =>
  [...document.body.querySelectorAll('button')].find(
    (item) => item.textContent === 'Duplicate as new assignment'
  );

it('offers the copy only once there are submissions', async () => {
  state.summaries = [{ id: 'a1', title: 'Quiz 1', submission_count: 0 }];
  await show();
  expect(trigger()).toBeUndefined();
});

it('hides the copy from graders', async () => {
  state.auth = { enabled: true, role: 'grader' };
  await show();
  expect(trigger()).toBeUndefined();
});

it('names the copy, makes it, and opens its page', async () => {
  await show();
  await act(async () => trigger()!.click());
  await settle();
  const input = document.body.querySelector('input')!;
  expect(input.value).toBe('Quiz 1 (copy)');

  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    'value'
  )!.set!;
  await act(async () => {
    setter.call(input, 'Quiz 2');
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  const submit = [...document.body.querySelectorAll('button')].find(
    (item) => item.textContent === 'Duplicate assignment'
  )!;
  await act(async () => submit.click());
  await settle();

  expect(duplicateAssignment).toHaveBeenCalledWith('a1', 'Quiz 2');
  expect(state.navigate).toHaveBeenCalledWith({
    to: '/assignments/$assignmentId',
    params: { assignmentId: 'new-id' },
  });
});
