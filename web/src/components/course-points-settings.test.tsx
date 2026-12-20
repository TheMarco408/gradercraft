// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { updateCoursePoints, type CoursePoints } from '@/api/course-points';
import { CoursePointsSettings } from './course-points-settings';

let points: CoursePoints;
let auth: { enabled: boolean; admin: boolean };

vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => auth },
}));
vi.mock('@/api/course-points', () => ({
  coursePointsQuery: {
    queryKey: ['course-points'],
    queryFn: async () => points,
  },
  updateCoursePoints: vi.fn(),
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
        <CoursePointsSettings />
      </QueryClientProvider>
    )
  );
  await settle();
}

function inputs() {
  return [...container.querySelectorAll<HTMLInputElement>('input')];
}

function type(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    'value'
  )!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

function save() {
  return [...container.querySelectorAll('button')].find(
    (item) => item.textContent === 'Save points'
  )!;
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  points = { default_points: 10, partial_fraction: 0.5, target_total: null };
  auth = { enabled: false, admin: false };
  vi.mocked(updateCoursePoints).mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('saves the defaults and the usual total', async () => {
  vi.mocked(updateCoursePoints).mockResolvedValue({
    default_points: 2.5,
    partial_fraction: 0.5,
    target_total: 100,
  });
  await render();
  const [perQuestion, , total] = inputs();
  await act(async () => type(perQuestion, '2.5'));
  await act(async () => type(total, '100'));
  await act(async () => save().click());
  await settle();
  expect(updateCoursePoints).toHaveBeenCalledWith({
    default_points: 2.5,
    partial_fraction: 0.5,
    target_total: 100,
  });
  expect(container.querySelector('[role="status"]')?.textContent).toBe(
    'Saved.'
  );
});

it('refuses points finer than a half', async () => {
  await render();
  await act(async () => type(inputs()[0], '2.25'));
  expect(save().disabled).toBe(true);
  expect(container.textContent).toContain('whole or half points');
});

it('is read-only for graders', async () => {
  auth = { enabled: true, admin: false };
  await render();
  expect(inputs()[0].disabled).toBe(true);
  expect(container.textContent).toContain('Only instructors');
});
