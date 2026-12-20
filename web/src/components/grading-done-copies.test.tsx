// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, expect, it, vi } from 'vitest';
import type { ReactNode } from 'react';
import { GradingDoneCopies } from './grading-done-copies';
import { deleteAllCopies } from '@/api/assistant';

const leftovers = { all_graded: true, copies: 2, size_bytes: 5 * 1024 * 1024 };

vi.mock('@/api/assistant', () => ({
  leftoversQuery: () => ({
    queryKey: ['assignments', 'a1', 'assistant', 'leftovers'],
    queryFn: async () => ({ ...leftovers }),
  }),
  deleteAllCopies: vi.fn(async () => ({
    deleted: 2,
    freed_bytes: 5 * 1024 * 1024,
    lines: [],
  })),
}));

vi.mock('@/components/ui/alert-dialog', () => {
  const Box = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  return {
    AlertDialog: ({
      open,
      children,
    }: {
      open: boolean;
      children: ReactNode;
    }) => (open ? <div role="dialog">{children}</div> : null),
    AlertDialogContent: Box,
    AlertDialogHeader: Box,
    AlertDialogTitle: Box,
    AlertDialogDescription: Box,
    AlertDialogFooter: Box,
    AlertDialogCancel: Box,
    AlertDialogAction: ({
      children,
      onClick,
    }: {
      children: ReactNode;
      onClick: (event: { preventDefault: () => void }) => void;
    }) => (
      <button data-action onClick={() => onClick({ preventDefault: () => {} })}>
        {children}
      </button>
    ),
  };
});

let root: Root;
let container: HTMLDivElement;

async function show() {
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () => {
    root.render(
      <QueryClientProvider client={client}>
        <GradingDoneCopies assignmentId="a1" />
      </QueryClientProvider>
    );
  });
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.mocked(deleteAllCopies).mockClear();
});

it('offers to delete the copies once grading is done, after a confirmation', async () => {
  Object.assign(leftovers, { all_graded: true, copies: 2 });
  await show();
  expect(container.textContent).toContain(
    'Grading is done. 2 copies for your assistant are left (5.0 MB).'
  );
  const offer = [...container.querySelectorAll('button')].find(
    (b) => b.textContent === 'Delete them'
  );
  await act(async () => offer!.click());
  expect(container.textContent).toContain(
    'results in a copy that were not merged are lost'
  );
  expect(deleteAllCopies).not.toHaveBeenCalled();
  await act(async () =>
    (container.querySelector('[data-action]') as HTMLButtonElement).click()
  );
  expect(deleteAllCopies).toHaveBeenCalledWith('a1');
  expect(container.textContent).toContain('Deleted 2 copies (freed 5.0 MB).');
});

it('shows nothing while answers are left to grade', async () => {
  Object.assign(leftovers, { all_graded: false, copies: 2 });
  await show();
  expect(container.textContent).toBe('');
});

it('shows nothing when no copy is left', async () => {
  Object.assign(leftovers, { all_graded: true, copies: 0 });
  await show();
  expect(container.textContent).toBe('');
});
