// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { CourseChecksSettings } from './course-checks-settings';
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

let root: Root;
let container: HTMLDivElement;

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
        <CourseChecksSettings />
      </QueryClientProvider>
    )
  );
  await settle();
}

function radio(label: string) {
  return [...container.querySelectorAll('label')]
    .find((item) => item.textContent === label)!
    .querySelector('input')!;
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
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('saves a choice when an instructor changes it', async () => {
  vi.mocked(updateCourseChecks).mockResolvedValue({
    ...checks,
    answer_areas: 'find',
  });
  await render();
  expect(container.textContent).toContain('always stops for a check');
  await act(async () => radio('Find them automatically').click());
  await settle();
  expect(updateCourseChecks).toHaveBeenCalledWith({ answer_areas: 'find' });
  expect(container.querySelector('[role="status"]')?.textContent).toBe(
    'Saved.'
  );
});

it('is read-only for graders', async () => {
  auth = { enabled: true, admin: false };
  await render();
  expect(radio('Always check').disabled).toBe(true);
  expect(container.textContent).toContain('Only instructors');
});
