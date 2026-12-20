// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ButtonHTMLAttributes, ReactNode } from 'react';
import { StartNextTermButton } from './next-term-dialog';
import { startNextTerm } from '@/api/next-term';

vi.mock('@/api/next-term', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@/api/next-term')>()),
  startNextTerm: vi.fn(),
}));
vi.mock('@/api/queries', () => ({
  assignmentsQuery: {
    queryKey: ['assignments'],
    queryFn: async () => [
      { id: 'a1', title: 'Quiz 1' },
      { id: 'a2', title: 'Midterm' },
    ],
  },
}));
vi.mock('@/components/course-folder-field', () => ({
  CourseFolderField: () => <div data-testid="course-folder" />,
  useFolderCheck: () => undefined,
}));
vi.mock('./ui/alert-dialog', () => {
  const Box = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  const Plain = ({
    children,
    ...props
  }: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: string }) => {
    delete props.variant;
    return <button {...props}>{children}</button>;
  };
  return {
    AlertDialog: Box,
    AlertDialogContent: Box,
    AlertDialogHeader: Box,
    AlertDialogFooter: Box,
    AlertDialogTitle: Box,
    AlertDialogDescription: Box,
    AlertDialogTrigger: Plain,
    AlertDialogCancel: Plain,
  };
});

let root: Root;
let container: HTMLDivElement;
const assign = vi.fn();

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

const course = {
  id: 'course-1',
  number: 'CS 101',
  name: 'Intro',
  term: 'fall' as const,
  year: 2026,
};

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('location', { assign });
  assign.mockReset();
  vi.mocked(startNextTerm)
    .mockReset()
    .mockResolvedValue({ url: '/courses/new-id/' } as never);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  await act(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <StartNextTermButton course={course} />
      </QueryClientProvider>
    )
  );
  await settle();
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

const boxes = () => [
  ...container.querySelectorAll<HTMLElement>('[role="checkbox"]'),
];
const start = () =>
  container.querySelector<HTMLButtonElement>('button[type="submit"]')!;

it('prefills the next term and ticks every assignment', () => {
  expect(
    container.querySelector<HTMLInputElement>('#next-term-number')!.value
  ).toBe('CS 101');
  expect(
    container.querySelector<HTMLInputElement>('#next-term-name')!.value
  ).toBe('Intro');
  // Fall 2026 → spring 2027.
  expect(container.textContent).toContain('Spring');
  expect(container.textContent).toContain('2027');
  expect(boxes().map((box) => box.getAttribute('aria-checked'))).toEqual([
    'true',
    'true',
  ]);
  expect(container.textContent).toContain('Quiz 1');
  expect(container.textContent).toContain('Midterm');
});

it('copies the ticked assignments and opens the new course', async () => {
  await act(async () => boxes()[1].closest('label')!.click());
  await act(async () => start().click());
  await settle();
  expect(startNextTerm).toHaveBeenCalledWith('course-1', {
    number: 'CS 101',
    name: 'Intro',
    term: 'spring',
    year: 2027,
    assignment_ids: ['a1'],
  });
  expect(assign).toHaveBeenCalledWith('/courses/new-id/');
});

it('shows the server’s reason when it fails and stays open', async () => {
  vi.mocked(startNextTerm).mockRejectedValue(new Error('Folder is in use.'));
  await act(async () => start().click());
  await settle();
  expect(container.textContent).toContain('Folder is in use.');
  expect(assign).not.toHaveBeenCalled();
});
