// @vitest-environment happy-dom
/** Checks that only instructors are offered "Edit rubric" on the Grade page (graders grade with the rubric they are given), and how groups of criteria are shown. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Answer, Question } from '@/api/queries';
import { GradePanel } from './grade-panel';

const state = vi.hoisted(() => ({
  auth: { enabled: false } as { enabled: boolean; role?: string },
}));

vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => state.auth },
  isInstructor: (auth?: { enabled: boolean; role?: string }) =>
    Boolean(auth && (!auth.enabled || auth.role === 'instructor')),
}));
// The grade editor talks to the server; the panel only needs its shape.
vi.mock('@/hooks/use-grade-editor', () => ({
  useGradeEditor: () => ({
    saved: { analysis: '' },
    recovered: [],
    draft: { labels: [], analysis: '' },
    blocker: { status: 'idle' },
    scoreInput: { current: null },
    feedback: { current: null },
    busy: false,
    saving: false,
    dirty: false,
    error: '',
  }),
}));
vi.mock('./rubric-edit-sheet', () => ({ RubricEditSheet: () => null }));
vi.mock('./grade-recovery-dialog', () => ({ GradeRecoveryDialog: () => null }));
vi.mock('@/hooks/use-grading-hotkeys', () => ({
  useGradingShortcutHints: () => ({
    shortcut: () => '',
    shortcutAria: () => '',
  }),
}));

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  state.auth = { enabled: false };
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

async function show(rubric: Partial<Question['rubric'][number]>[] = []) {
  act(() =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <GradePanel
          assignmentId="a1"
          question={{ id: 'q1', points: 2, rubric } as unknown as Question}
          answer={{ version: null } as unknown as Answer}
          navigating={false}
          onNext={undefined}
          regrade={null}
        />
      </QueryClientProvider>
    )
  );
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

const edit = () => container.querySelector('button[title*="rubric"]');

it('offers Edit rubric to an instructor', async () => {
  state.auth = { enabled: true, role: 'instructor' };
  await show();
  expect(edit()).not.toBeNull();
});

it('hides Edit rubric from a grader', async () => {
  state.auth = { enabled: true, role: 'grader' };
  await show();
  expect(edit()).toBeNull();
});

it('puts the criteria of a group under its name', async () => {
  const criterion = (name: string, group: string, pick_one = false) => ({
    label: `Partially Correct - ${group} - ${name}`,
    points_delta: -1,
    group,
    pick_one,
  });
  await show([
    { label: 'Correct', points_delta: 0 },
    criterion('Semicolon', 'Syntax'),
    criterion('Return', 'Syntax'),
    criterion('Mostly', 'Logic', true),
    { label: 'Partially Correct - Style', points_delta: -1 },
  ]);
  const texts = [
    ...container.querySelectorAll('fieldset > p, fieldset button'),
  ].map((each) => each.textContent);
  expect(texts).toEqual([
    'Correct0',
    'SyntaxChoose all that apply',
    'Syntax: Semicolon-1',
    'Syntax: Return-1',
    'LogicChoose one',
    'Logic: Mostly-1',
    'Partially Correct - Style-1',
  ]);
});
