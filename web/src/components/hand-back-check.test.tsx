// @vitest-environment happy-dom
/** The Ready to hand back? panel: its verdict, its lists and anonymity. */
import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { HandBackCheck as Check } from '@/api/hand-back';
import { usePreferences } from '@/stores/preferences';
import { HandBackCheck } from './hand-back-check';

const state = vi.hoisted(() => ({ check: null as unknown }));

vi.mock('@/api/hand-back', () => ({
  handBackCheckQuery: (id: string) => ({
    queryKey: ['assignments', id, 'hand-back-check'],
    queryFn: async () => state.check,
  }),
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({
    to,
    search,
    children,
  }: {
    to: string;
    search?: object;
    children: ReactNode;
  }) => (
    <a href={to.split('/').at(-1)} data-search={JSON.stringify(search)}>
      {children}
    </a>
  ),
}));

const example = (
  more: Partial<Check['problems'][number]['examples'][number]>
) => ({
  submission_id: 2,
  question_ids: ['q1'],
  student_name: 'Ann Li',
  student_id: '10001',
  ...more,
});

const notReady: Check = {
  ready: false,
  papers: 5,
  graded_answers: 9,
  total_answers: 12,
  problems: [
    {
      kind: 'blocking',
      reason: 'ungraded',
      count: 5,
      students: 4,
      detail: '5 answers are not graded yet (4 students).',
      question_ids: ['q1'],
      examples: [
        example({}),
        example({ submission_id: 3, student_name: 'Bo Diaz' }),
      ],
      more: 2,
    },
    {
      kind: 'blocking',
      reason: 'no-student-id',
      count: 1,
      students: 1,
      detail: '1 paper has no student ID.',
      question_ids: [],
      examples: [
        example({ submission_id: 4, question_ids: [], student_name: '' }),
      ],
      more: 0,
    },
    {
      kind: 'warning',
      reason: 'no-paper',
      count: 1,
      students: 1,
      detail:
        '1 student on the roster has no paper. They count as absent, not scored zero.',
      question_ids: [],
      examples: [
        example({
          submission_id: null,
          question_ids: [],
          student_name: 'Cy Park',
        }),
      ],
      more: 0,
    },
  ],
};

let container: HTMLDivElement;
let root: Root;
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  usePreferences.setState({ anonymousGrading: false });
  container = document.body.appendChild(document.createElement('div'));
  root = createRoot(container);
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

async function render(check: Check) {
  state.check = check;
  await act(async () => {
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <HandBackCheck
          assignmentId="a"
          columnsOf={() => [{ id: 'q1', label: '1.1', points: 4 }]}
        />
      </QueryClientProvider>
    );
  });
  await vi.waitFor(() =>
    expect(container.textContent).not.toContain('Checking whether')
  );
}

it('says not ready, and lists blocking problems apart from warnings', async () => {
  await render(notReady);
  const text = container.textContent ?? '';
  expect(text).toContain('Not ready yet');
  expect(text).toContain('9 of 12 answers graded');
  expect(text.indexOf('Fix before handing back')).toBeLessThan(
    text.indexOf('Worth a look')
  );
  expect(text).toContain('5 answers are not graded yet');
  expect(text).toContain('Questions: 1.1');
  // Four papers have ungraded answers and two are named, so two more, not
  // three: the five answers are not five papers.
  expect(text).toContain('and 2 more');
  const links = [...container.querySelectorAll('a')];
  expect(links.map((link) => link.getAttribute('href'))).toEqual([
    'grade',
    'grade',
    'submissions',
    'submissions',
  ]);
  expect(links[0].dataset.search).toBe('{"submission":2,"question":"q1"}');
  expect(text).toContain('Cy Park');
});

it('says ready when nothing is missing', async () => {
  await render({
    ready: true,
    papers: 2,
    graded_answers: 6,
    total_answers: 6,
    problems: [],
  });
  const text = container.textContent ?? '';
  expect(text).toContain('Nothing is missing');
  expect(text).not.toContain('Not ready');
  expect(text).toContain('6 of 6 answers graded');
});

it('hides names and students without a paper while grading is anonymous', async () => {
  usePreferences.setState({ anonymousGrading: true });
  await render(notReady);
  const text = container.textContent ?? '';
  expect(text).toContain('Submission 2');
  expect(text).not.toMatch(/Ann|Bo|Cy|absent/);
});
