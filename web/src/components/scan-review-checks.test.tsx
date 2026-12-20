// @vitest-environment happy-dom
import { act, forwardRef, type AnchorHTMLAttributes } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { SkipSplitCheck, UncheckedAreasWarning } from './scan-review-checks';
import { updateCourseChecks, type CourseChecks } from '@/api/course-checks';

let checks: CourseChecks;
let unchecked: string[];

vi.mock('@tanstack/react-router', () => ({
  Link: forwardRef<
    HTMLAnchorElement,
    AnchorHTMLAttributes<HTMLAnchorElement> & { to: string }
  >(({ to, ...props }, ref) => {
    const {
      params: _params,
      search: _search,
      ...rest
    } = props as Record<string, unknown>;
    return <a ref={ref} href={to} {...rest} />;
  }),
}));
vi.mock('@/api/auth', () => ({
  authQuery: {
    queryKey: ['auth'],
    queryFn: async () => ({ enabled: false, admin: false }),
  },
}));
vi.mock('@/api/course-checks', () => ({
  courseChecksQuery: {
    queryKey: ['course-checks'],
    queryFn: async () => checks,
  },
  updateCourseChecks: vi.fn(),
}));
vi.mock('@/api/outline', () => ({
  outlineQuery: (id: string) => ({
    queryKey: ['assignments', id, 'outline', null],
    queryFn: async () => ({ versions: ['A'], unchecked_versions: unchecked }),
  }),
}));

let root: Root;
let container: HTMLDivElement;

async function render() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <UncheckedAreasWarning assignmentId="a1" />
        <SkipSplitCheck disabled={false} />
      </QueryClientProvider>
    )
  );
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  checks = {
    answer_areas: 'ask',
    check_answer_areas: 'ask',
    check_splits: 'always',
  };
  unchecked = [];
  vi.mocked(updateCourseChecks).mockReset();
  vi.mocked(updateCourseChecks).mockResolvedValue(checks);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('warns without blocking when areas are not checked', async () => {
  unchecked = ['A'];
  await render();
  expect(container.textContent).toContain(
    "The answer areas for this assignment haven't been checked yet."
  );
  expect(container.querySelector('a')?.textContent).toBe('Open the outline');
});

it('shows no warning when everything is checked', async () => {
  await render();
  expect(container.textContent).not.toContain("haven't been checked");
});

it('turns the split check skip on', async () => {
  await render();
  const box = container.querySelector<HTMLElement>('[role="checkbox"]')!;
  expect(container.textContent).toContain(
    'Skip this check next time when nothing is flagged'
  );
  await act(async () => box.click());
  expect(updateCourseChecks).toHaveBeenCalledWith({
    check_splits: 'skip_when_clean',
  });
});
