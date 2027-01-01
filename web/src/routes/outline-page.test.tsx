// @vitest-environment happy-dom
/**
 * Checks the Outline page's full height: what it hides, that unsaved work
 * survives it, and which presses of Escape leave it.
 */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { AssignmentOutline } from '@/api/outline';
import { useOutlineFullHeight } from '@/stores/outline-full-height';
import OutlinePage from './outline-page';

const outline = vi.hoisted(() => ({
  version: '',
  versions: [''],
  versions_with_template: [''],
  versions_with_regions: [],
  revision: 'r1',
  lock: null,
  submissions: 0,
  template: { filename: 'quiz.pdf', page_count: 1, sha256: 'abc' },
  outline: { questions: [], name: null, student_id: null },
}));
const mounts = vi.hoisted(() => ({ template: 0, versions: 0 }));

vi.mock('@/router', () => ({
  outlineRoute: {
    useLoaderData: () => ({ assignment: { id: 'a1' }, outline }),
    useSearch: () => ({}),
    useNavigate: () => vi.fn(),
  },
}));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children?: unknown }) => <a>{children as string}</a>,
  useBlocker: vi.fn(),
}));
vi.mock('@/api/outline', async (original) => ({
  ...(await original()),
  outlineQuery: () => ({
    queryKey: ['outline'],
    queryFn: async () => outline as unknown as AssignmentOutline,
    staleTime: Infinity,
  }),
}));
vi.mock('@/api/assignment-styles', () => ({
  assignmentStylesQuery: { queryKey: ['styles'], queryFn: async () => [] },
}));
vi.mock('@/hooks/use-can-change-key', () => ({
  useCanChangeKey: () => true,
  KEY_INSTRUCTORS_ONLY: '',
}));
vi.mock('@/components/outline-template', async () => {
  const { useEffect } = await import('react');
  return {
    OutlineTemplate: () => {
      useEffect(() => void mounts.template++, []);
      return (
        <div data-owner="k" tabIndex={0} onKeyDown={(e) => e.preventDefault()}>
          box
        </div>
      );
    },
  };
});
vi.mock('@/components/outline-versions', async () => {
  const { useEffect } = await import('react');
  return {
    OutlineVersions: () => {
      useEffect(() => void mounts.versions++, []);
      return <button type="button">Versions</button>;
    },
  };
});
vi.mock('@/components/scan-setup-panel', () => ({
  ScanSetupSummary: () => <p>Scan summary</p>,
}));
vi.mock('@/components/answer-area-check', () => ({
  AnswerAreaCheck: () => null,
}));
vi.mock('@/components/answer-area-choice', () => ({
  AnswerAreaChoice: () => null,
}));

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  (
    globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
  ).IS_REACT_ACT_ENVIRONMENT = true;
  mounts.template = 0;
  mounts.versions = 0;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  act(() =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <OutlinePage />
      </QueryClientProvider>
    )
  );
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

const button = (name: string) =>
  [...container.querySelectorAll('button')].find(
    (item) => item.textContent === name
  )!;
const click = (name: string) => act(() => button(name).click());
const escape = (target: Element) =>
  act(() => {
    target.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Escape',
        bubbles: true,
        cancelable: true,
      })
    );
  });
const heading = () => container.querySelector('h1')!.closest('[hidden]');
const isFull = () => useOutlineFullHeight.getState().fullHeight;

it('hides the heading and notes, and brings them back', () => {
  expect(heading()).toBeNull();
  click('Full height');
  expect(heading()?.textContent).toContain('Scan summary');
  expect(button('Save outline')).toBeTruthy();
  click('Exit full height');
  expect(heading()).toBeNull();
});

it('keeps an unsaved edit and rebuilds nothing', () => {
  click('New question');
  click('Full height');
  click('Exit full height');
  expect(
    container.querySelector('[aria-label="Questions"] input')
  ).toBeTruthy();
  expect(container.textContent).toContain('Unsaved changes.');
  expect(mounts).toEqual({ template: 1, versions: 1 });
});

it('leaves on Escape only when nothing else used the key', () => {
  click('New question');
  click('Full height');
  // A box, a field and an open menu each keep the key.
  escape(container.querySelector('[data-owner]')!);
  escape(container.querySelector('input')!);
  const menu = document.createElement('div');
  menu.setAttribute('role', 'menu');
  document.body.append(menu);
  escape(document.body);
  expect(isFull()).toBe(true);
  menu.remove();
  escape(document.body);
  expect(isFull()).toBe(false);
});

it('is forgotten on leaving the page', () => {
  click('Full height');
  act(() => root.render(null));
  expect(isFull()).toBe(false);
});

it('says that GraderCraft drew the boxes of its own PDF', () => {
  expect(container.textContent).toContain('GraderCraft draws the boxes again');
});
