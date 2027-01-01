// @vitest-environment happy-dom
/**
 * Tests of the Tools menu on the Grade page: it starts closed, what it opens
 * stays open once the menu has closed, and the AI's progress is never in it.
 */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { planAiDrafts } from '@/api/queries';
import { usePreferences } from '@/stores/preferences';
import { GradeTools } from './grade-tools';

const state = vi.hoisted(() => ({
  job: null as object | null,
  auth: { enabled: false } as { enabled: boolean; role?: string },
}));
vi.mock('@/lib/handwriting-ai', () => ({
  useHandwritingAi: () => ({ available: true, kind: 'cloud', reason: '' }),
}));
vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => state.auth },
}));
vi.mock('@/api/queries', () => ({
  aiDraftJobQuery: () => ({
    queryKey: ['drafts'],
    queryFn: async () => state.job,
  }),
  planAiDrafts: vi.fn(),
  startAiDrafts: vi.fn(),
  cancelAiDrafts: vi.fn(),
  dismissAiDrafts: vi.fn(),
}));
// The window itself has its own tests.
vi.mock('./paper-boxes', () => ({
  PaperBoxesDialog: ({ open }: { open: boolean }) =>
    open ? <p>Marking window</p> : null,
}));

let root: Root;
let container: HTMLDivElement;

const text = () => document.body.textContent ?? '';
const button = (label: string) =>
  [...document.querySelectorAll('button')].find((item) =>
    item.textContent?.trim().startsWith(label)
  );

/** Lets queries and the menu's own effects finish. */
async function settle() {
  await act(async () => new Promise((done) => setTimeout(done, 30)));
}

async function show(submissionId: number | undefined = 1) {
  await act(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <GradeTools
          assignmentId="a"
          submissionId={submissionId}
          questionId="1"
        />
      </QueryClientProvider>
    )
  );
  await settle();
}

async function click(label: string) {
  const element = button(label);
  if (!element) throw new Error(`Missing button: ${label}`);
  await act(async () => {
    element.focus();
    element.click();
  });
  await settle();
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  state.job = null;
  state.auth = { enabled: false };
  vi.mocked(planAiDrafts).mockReset();
  usePreferences.setState({
    anonymousGrading: false,
    gradingBindings: {},
    gradingShortcuts: true,
  });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

it('starts closed and lists the controls once opened', async () => {
  await show();
  expect(button('Mark answers')).toBeUndefined();
  await click('Tools');
  expect(text()).toContain('Anonymous grading');
  expect(button('Shortcuts')).toBeDefined();
  expect(button('Mark answers')).toBeDefined();
  expect(button('Draft grades with built-in AI')).toBeDefined();
  // Only instructors with sign-in on divide grading.
  expect(button('Assign graders')).toBeUndefined();
});

it('offers Assign graders to an instructor, and no marking without a paper', async () => {
  state.auth = { enabled: true, role: 'instructor' };
  await act(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <GradeTools
          assignmentId="a"
          submissionId={undefined}
          questionId={undefined}
        />
      </QueryClientProvider>
    )
  );
  await settle();
  await click('Tools');
  expect(button('Assign graders')).toBeDefined();
  expect(button('Mark answers')).toBeUndefined();
});

it('closes the menu and keeps open what was chosen', async () => {
  await show();
  await click('Tools');
  await click('Mark answers');
  expect(text()).toContain('Marking window');
  expect(button('Shortcuts')).toBeUndefined();
});

it('opens the shortcuts from the menu, and with their key while it is closed', async () => {
  await show();
  await click('Tools');
  await click('Shortcuts');
  expect(text()).toContain('Keyboard shortcuts');
  expect(button('Mark answers')).toBeUndefined();
  await click('Tools');
  await click('Tools');
  expect(text()).not.toContain('Keyboard shortcuts');

  await act(async () =>
    document.body.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: '?',
        code: 'Slash',
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      })
    )
  );
  await settle();
  expect(text()).toContain('Keyboard shortcuts');
});

it('shows outside the menu that names are hidden and what the AI does', async () => {
  usePreferences.setState({ anonymousGrading: true });
  state.job = { status: 'starting', message: '', questions: [] };
  await show();
  expect(text()).toContain('Names hidden');
  expect(text()).toContain('Starting the AI…');
  expect(button('Cancel AI')).toBeDefined();
});

it('shows an error from drafting after the menu has closed', async () => {
  vi.mocked(planAiDrafts).mockRejectedValue(new Error('No key'));
  await show();
  await click('Tools');
  await click('Draft grades with built-in AI');
  expect(button('Mark answers')).toBeUndefined();
  expect(container.querySelector('[role="alert"]')?.textContent).toContain(
    'No key'
  );
});
