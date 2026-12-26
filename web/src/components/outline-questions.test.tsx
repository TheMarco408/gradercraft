// @vitest-environment happy-dom
/**
 * Checks what the Outline editor asks before unsaved changes or boxes are lost,
 * and that nothing goes ahead until the question on the page is answered.
 */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  generateTemplate,
  saveOutline,
  type AssignmentOutline,
} from '@/api/outline';
import { startFindingAreas } from '@/lib/find-areas';
import { OutlineEditor } from './outline-editor';

const blocker = vi.hoisted(() => ({
  shouldBlock: undefined as undefined | (() => Promise<boolean>),
}));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children?: unknown }) => <a>{children as string}</a>,
  useBlocker: (options: { shouldBlockFn: () => Promise<boolean> }) => {
    blocker.shouldBlock = options.shouldBlockFn;
  },
}));
vi.mock('@/api/outline', async (original) => ({
  ...(await original()),
  saveOutline: vi.fn(),
  generateTemplate: vi.fn(),
}));
vi.mock('@/lib/find-areas', () => ({
  startFindingAreas: vi.fn(async () => {}),
  areasAfterTemplate: vi.fn(),
}));
vi.mock('@/api/assignment-styles', () => ({
  assignmentStylesQuery: { queryKey: ['styles'], queryFn: async () => [] },
}));
vi.mock('./outline-template', () => ({ OutlineTemplate: () => null }));
vi.mock('./answer-area-check', () => ({ AnswerAreaCheck: () => null }));
vi.mock('./answer-area-choice', () => ({ AnswerAreaChoice: () => null }));

const box = { page: 1, bbox: [0.1, 0.2, 0.5, 0.1] };

/** An outline with one question, which has a box. */
function outlineOf(change: object = {}) {
  return {
    version: '',
    versions: [''],
    versions_with_template: [''],
    revision: 'r1',
    lock: null,
    submissions: 0,
    can_find_areas: true,
    template: { filename: 'quiz.pdf', page_count: 1, sha256: 'abc' },
    outline: {
      questions: [
        { id: 'q1', title: 'Limits', points: 3, boxes: [box], parts: [] },
      ],
      name_box: null,
      id_box: null,
    },
    ...change,
  } as unknown as AssignmentOutline;
}

let root: Root;
let container: HTMLDivElement;

function show(outline: AssignmentOutline) {
  return act(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <OutlineEditor
          assignmentId="a1"
          outline={outline}
          settled
          paused={false}
          chooseAreas={false}
          onChooseHandled={() => {}}
          onDirtyChange={() => {}}
        />
      </QueryClientProvider>
    )
  );
}

beforeEach(() => {
  (
    globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
  ).IS_REACT_ACT_ENVIRONMENT = true;
  vi.clearAllMocks();
  // As in the desktop app: the answer comes later, which must not count as yes.
  vi.stubGlobal('confirm', async () => false);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

const press = (label: string) =>
  act(async () => {
    const found = [
      ...document.querySelectorAll<HTMLElement>('button, [role="menuitem"]'),
    ].find(
      (item) =>
        item.textContent === label || item.getAttribute('aria-label') === label
    );
    if (!found) throw new Error(`No button ${label}`);
    found.click();
  });
const asked = () =>
  document.querySelector('[role="alertdialog"]')?.textContent ?? '';

/** Try to leave the page; the result says whether leaving was stopped. */
async function leave() {
  let stopped: boolean | undefined;
  await act(async () => {
    void blocker.shouldBlock!().then((value) => (stopped = value));
  });
  return () => stopped;
}

it('leaves without a question when nothing changed', async () => {
  await show(outlineOf());
  expect((await leave())()).toBe(false);
});

it('waits for an answer before leaving with unsaved changes', async () => {
  await show(outlineOf());
  await press('New question');
  const stopped = await leave();
  expect(asked()).toContain('Save your outline changes?');
  expect(stopped()).toBeUndefined();
  await press('Stay here');
  expect(stopped()).toBe(true);
  expect(container.textContent).toContain('Unsaved changes.');

  const again = await leave();
  await press('Leave without saving');
  expect(again()).toBe(false);
  expect(saveOutline).not.toHaveBeenCalled();
});

it('saves and then leaves', async () => {
  vi.mocked(saveOutline).mockResolvedValue(outlineOf({ revision: 'r2' }));
  await show(outlineOf());
  await press('New question');
  const stopped = await leave();
  await press('Save and leave');
  expect(saveOutline).toHaveBeenCalledOnce();
  expect(stopped()).toBe(false);
});

it('stays with the changes when saving fails', async () => {
  vi.mocked(saveOutline).mockRejectedValue(new Error('Disk full'));
  await show(outlineOf());
  await press('New question');
  const stopped = await leave();
  await press('Save and leave');
  expect(stopped()).toBe(true);
  expect(container.textContent).toContain('Unsaved changes.');
  expect(container.querySelector('[role="alert"]')).not.toBeNull();
});

it('does not offer to save over a newer outline, and asks to load it', async () => {
  await show(outlineOf());
  await press('New question');
  await show(outlineOf({ revision: 'r2' }));
  const stopped = await leave();
  expect(asked()).not.toContain('Save and leave');
  await press('Stay here');
  expect(stopped()).toBe(true);

  await press('Load the latest outline');
  await press('Keep my changes');
  expect(container.textContent).toContain('Unsaved changes.');
  await press('Load the latest outline');
  await press('Load latest');
  expect(container.textContent).not.toContain('Unsaved changes.');
});

it('replaces boxes and the template only after a yes', async () => {
  vi.mocked(generateTemplate).mockResolvedValue(outlineOf({ revision: 'r2' }));
  await show(outlineOf());
  await press('Template options');
  await press('Find answer areas');
  expect(asked()).toContain('Replace the boxes you have');
  await press('Keep my boxes');
  expect(startFindingAreas).not.toHaveBeenCalled();
  await press('Template options');
  await press('Find answer areas');
  await press('Replace boxes');
  expect(startFindingAreas).toHaveBeenCalledOnce();

  await press('Template options');
  await press('Use generated PDF');
  expect(generateTemplate).not.toHaveBeenCalled();
  await press('Replace template');
  expect(generateTemplate).toHaveBeenCalledOnce();
});

it('changes nothing when the page goes away before the answer', async () => {
  await show(outlineOf());
  await press('New question');
  const stopped = await leave();
  await act(async () => root.render(null));
  expect(stopped()).toBe(true);
});

it('asks about cutting answers again before saving on the way out', async () => {
  await show(
    outlineOf({
      lock: { scope: 'questions', reason: 'Papers were added.' },
      submissions: { count: 2, graded: {}, rematchable: 0 },
    })
  );
  await press('Question 1 actions');
  await press('Place a box to move with arrow keys');
  const stopped = await leave();
  await press('Save…');
  expect(stopped()).toBe(true);
  expect(saveOutline).not.toHaveBeenCalled();
  expect(document.body.textContent).toContain('Crop 2 submissions again?');
});

it('sends the teacher to the page that holds the questions', async () => {
  await show(outlineOf({ versions_with_own_pdf: [] }));
  expect(container.textContent).toContain('Edit on the Questions page');
  await show(outlineOf({ versions_with_own_pdf: [''] }));
  expect(container.textContent).toContain('Edit questions on Answers & rubric');
});
