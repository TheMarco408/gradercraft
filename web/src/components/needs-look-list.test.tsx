// @vitest-environment happy-dom
/** The Needs a look list: where rows lead, and what anonymous grading hides. */
import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { NeedsLook } from '@/api/needs-look';
import { needsLookRows } from '@/lib/needs-look';
import { NeedsLookList } from './needs-look-list';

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

const entry = (more: Partial<NeedsLook>): NeedsLook => ({
  reason: 'regrade-open',
  severity: 'high',
  detail: 'A regrade was requested and is still open.',
  submission_id: 2,
  question_ids: ['q1'],
  student_name: 'Ann Li',
  student_id: '10001',
  ...more,
});

const entries = [
  entry({}),
  entry({
    reason: 'off-roster',
    detail: 'The student ID is not on the class roster.',
    submission_id: 1,
    question_ids: [],
    student_name: 'Bo Diaz',
    student_id: '10002',
  }),
  entry({
    reason: 'no-paper',
    severity: 'medium',
    detail: 'No submission.',
    submission_id: null,
    question_ids: [],
    student_name: 'Cy Park',
    student_id: '10003',
  }),
];

let container: HTMLDivElement;
let root: Root;
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.body.appendChild(document.createElement('div'));
  root = createRoot(container);
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

function render(anonymous: boolean, search = '') {
  act(() =>
    root.render(
      <NeedsLookList
        assignmentId="a"
        rows={needsLookRows(entries, anonymous, search)}
        anonymous={anonymous}
        columnsOf={() => [{ id: 'q1', label: '1', points: 4 }]}
        searching={search !== ''}
      />
    )
  );
  return [...container.querySelectorAll('a')];
}

it('opens the answer, or the Submissions page for a student', () => {
  const links = render(false);
  expect(links.map((link) => link.getAttribute('href'))).toEqual([
    'grade',
    'submissions',
    'submissions',
  ]);
  expect(links[0].dataset.search).toBe('{"submission":2,"question":"q1"}');
  expect(links[0].textContent).toContain('Question 1: A regrade');
  expect(container.textContent).toContain('Cy Park');
});

it('hides names, IDs and their order while grading is anonymous', () => {
  const links = render(true);
  expect(links).toHaveLength(2);
  expect(links[0].textContent).toContain('Submission 1');
  expect(container.textContent).not.toMatch(/Ann|Bo|Cy|1000/);
  // A search for a name must not give it away either.
  expect(needsLookRows(entries, true, 'ann')).toEqual([]);
  expect(needsLookRows(entries, false, 'ann')).toHaveLength(1);
});

it('says so when nothing needs a look', () => {
  act(() =>
    root.render(
      <NeedsLookList
        assignmentId="a"
        rows={[]}
        anonymous={false}
        columnsOf={() => []}
        searching={false}
      />
    )
  );
  expect(container.textContent).toContain('Nothing needs a look');
});
