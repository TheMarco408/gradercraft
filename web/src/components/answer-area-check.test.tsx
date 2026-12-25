// @vitest-environment happy-dom
/** Checks the answer areas notice, in its normal and its full height shape. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { AnswerAreaCheck } from './answer-area-check';
import { setOutlineFullHeight } from '@/stores/outline-full-height';
import { updateCourseChecks, type CourseChecks } from '@/api/course-checks';
import { decideAreaCheck, type AssignmentOutline } from '@/api/outline';
import { startFindingAreas } from '@/lib/find-areas';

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
vi.mock('@/api/outline', () => ({ decideAreaCheck: vi.fn() }));
vi.mock('@/lib/find-areas', () => ({ startFindingAreas: vi.fn() }));

let root: Root;
let container: HTMLDivElement;

async function settle() {
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

async function render(area_check: AssignmentOutline['area_check']) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <AnswerAreaCheck
          assignmentId="a1"
          outline={{ version: 'A', area_check } as AssignmentOutline}
        />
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
    answer_areas: 'find',
    check_answer_areas: 'ask',
    check_splits: 'always',
  };
  auth = { enabled: false, admin: false };
  vi.mocked(updateCourseChecks).mockReset();
  vi.mocked(decideAreaCheck).mockReset();
  vi.mocked(startFindingAreas).mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  setOutlineFullHeight(false);
  await act(async () => root.unmount());
  container.remove();
});

it('shows progress while finding', async () => {
  await render({ status: 'finding', reasons: [], error: null });
  expect(container.querySelector('[role="status"]')?.textContent).toContain(
    'You can leave this page'
  );
});

it('shows the error and tries again when finding failed', async () => {
  vi.mocked(startFindingAreas).mockResolvedValue({} as AssignmentOutline);
  await render({ status: 'failed', reasons: [], error: 'No text found.' });
  expect(container.textContent).toContain('No text found.');
  await act(async () => button('Try again').click());
  await settle();
  expect(startFindingAreas).toHaveBeenCalledWith(expect.anything(), 'a1', 'A');
});

it('confirms and remembers the choice for instructors', async () => {
  vi.mocked(decideAreaCheck).mockResolvedValue({} as AssignmentOutline);
  vi.mocked(updateCourseChecks).mockResolvedValue(checks);
  await render({ status: 'unchecked', reasons: [], error: null });
  expect(button('Skip checking').disabled).toBe(false);
  const remember = container.querySelector<HTMLElement>('[role="checkbox"]')!;
  expect(container.textContent).toContain('Remember my choice for this course');
  await act(async () => remember.click());
  await act(async () => button('Confirm areas').click());
  await settle();
  expect(decideAreaCheck).toHaveBeenCalledWith('a1', 'A', 'confirm');
  expect(updateCourseChecks).toHaveBeenCalledWith({
    check_answer_areas: 'always',
  });
});

it('does not allow skipping when GraderCraft flagged something', async () => {
  await render({
    status: 'unchecked',
    reasons: ['Question 3 has no box.'],
    error: null,
  });
  expect(container.textContent).toContain('GraderCraft flagged:');
  expect(container.textContent).toContain('Question 3 has no box.');
  expect(button('Skip checking').disabled).toBe(true);
  expect(button('Confirm areas').disabled).toBe(false);
});

it('hides the remember box for graders', async () => {
  auth = { enabled: true, admin: false };
  await render({ status: 'unchecked', reasons: [], error: null });
  expect(container.textContent).not.toContain('Remember my choice');
});

const full = (on: boolean) => act(async () => setOutlineFullHeight(on));
const unchecked = (reasons: string[] = []) => ({
  status: 'unchecked' as const,
  reasons,
  error: null,
});

it('becomes one short row in full height, with the same buttons', async () => {
  setOutlineFullHeight(true);
  await render(unchecked());
  expect(container.textContent).toContain(
    'Adjust any box that is off, then confirm.'
  );
  expect(container.textContent).not.toContain('crops that answer badly');
  expect(container.textContent).not.toContain('Remember my choice');
  expect(button('Confirm areas').disabled).toBe(false);
  expect(button('Skip checking').disabled).toBe(false);
  await act(async () => button('Options').click());
  expect(container.textContent).toContain('Remember my choice for this course');
});

it('opens and closes what was flagged in full height', async () => {
  setOutlineFullHeight(true);
  await render(unchecked(['Question 3 has no box.', 'Page 2 is blank.']));
  expect(container.textContent).not.toContain('Question 3 has no box.');
  expect(button('Skip checking').disabled).toBe(true);
  const toggle = button('2 things to look at');
  await act(async () => toggle.click());
  expect(toggle.getAttribute('aria-expanded')).toBe('true');
  expect(container.textContent).toContain('Question 3 has no box.');
  expect(container.textContent).toContain("Checking can't be skipped");
  await act(async () => toggle.click());
  expect(container.textContent).not.toContain('Question 3 has no box.');
});

it('has nothing to open for a grader when nothing was flagged', async () => {
  auth = { enabled: true, admin: false };
  setOutlineFullHeight(true);
  await render(unchecked());
  expect(button('Options')).toBeUndefined();
});

it('keeps the ticked box and a running request when switching', async () => {
  let fail: (cause: Error) => void = () => {};
  vi.mocked(decideAreaCheck).mockReturnValue(
    new Promise((_, reject) => (fail = reject))
  );
  await render(unchecked());
  await act(async () =>
    container.querySelector<HTMLElement>('[role="checkbox"]')!.click()
  );
  await act(async () => button('Confirm areas').click());
  await full(true);
  expect(button('Confirming…').disabled).toBe(true);
  await act(async () => fail(new Error('No connection.')));
  await settle();
  // The error shows in full without opening anything.
  expect(container.textContent).toContain('No connection.');
  await act(async () => button('Options').click());
  expect(
    container.querySelector('[role="checkbox"]')!.getAttribute('aria-checked')
  ).toBe('true');
  await full(false);
  expect(container.textContent).toContain('crops that answer badly');
});

it('keeps finding and failure readable in full height', async () => {
  setOutlineFullHeight(true);
  await render({ status: 'finding', reasons: [], error: null });
  expect(container.querySelector('[role="status"]')?.textContent).toContain(
    'You can leave this page'
  );
  await render({ status: 'failed', reasons: [], error: 'No text found.' });
  expect(container.textContent).toContain('No text found.');
  expect(button('Try again')).toBeTruthy();
});
