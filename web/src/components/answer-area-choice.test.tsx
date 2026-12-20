// @vitest-environment happy-dom
import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { AnswerAreaChoice } from './answer-area-choice';
import { updateCourseChecks, type CourseChecks } from '@/api/course-checks';

let checks: CourseChecks;
let auth: { enabled: boolean; admin: boolean };

vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => auth },
}));
vi.mock('@/api/course-checks', () => ({
  courseChecksQuery: {
    queryKey: ['course-checks'],
    queryFn: async () => checks,
  },
  updateCourseChecks: vi.fn(),
}));
vi.mock('./ui/alert-dialog', () => {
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
  };
});

let root: Root;
let container: HTMLDivElement;
const onFind = vi.fn();
const onOpenChange = vi.fn();

async function settle() {
  for (let i = 0; i < 3; i++)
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
        <AnswerAreaChoice open onOpenChange={onOpenChange} onFind={onFind} />
      </QueryClientProvider>
    )
  );
  await settle();
}

function button(text: string) {
  return [...container.querySelectorAll('button')].find((item) =>
    item.textContent?.includes(text)
  )!;
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  checks = {
    answer_areas: 'ask',
    check_answer_areas: 'ask',
    check_splits: 'always',
  };
  auth = { enabled: false, admin: false };
  vi.mocked(updateCourseChecks).mockReset();
  vi.mocked(updateCourseChecks).mockResolvedValue(checks);
  onFind.mockReset();
  onFind.mockResolvedValue(undefined);
  onOpenChange.mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('remembers finding, then starts it', async () => {
  await render();
  expect(container.textContent).toContain(
    'How should GraderCraft find the answer areas?'
  );
  await act(async () =>
    container.querySelector<HTMLElement>('[role="checkbox"]')!.click()
  );
  await act(async () => button('Find them for me').click());
  await settle();
  expect(updateCourseChecks).toHaveBeenCalledWith({ answer_areas: 'find' });
  expect(onFind).toHaveBeenCalled();
  expect(onOpenChange).toHaveBeenCalledWith(false);
});

it('draws by hand without starting the search or remembering', async () => {
  await render();
  await act(async () => button("I'll draw them myself").click());
  await settle();
  expect(onFind).not.toHaveBeenCalled();
  expect(updateCourseChecks).not.toHaveBeenCalled();
  expect(onOpenChange).toHaveBeenCalledWith(false);
});

it('hides remembering from graders', async () => {
  auth = { enabled: true, admin: false };
  await render();
  expect(container.querySelector('[role="checkbox"]')).toBeNull();
});
