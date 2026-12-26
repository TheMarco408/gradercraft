// @vitest-environment happy-dom
/** Tests what differs between writing a new assignment and editing a saved
 * one: the PDF preview, and the way back. */
import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { QAPreview } from '@/api/queries';
import type { EditorView } from './visual-question-editor';

const preview = {
  document: { title: 'Quiz', questions: [], versions: [] },
  warnings: [],
  notes: [],
} as unknown as QAPreview;
let wide = true;
let outline: QAPreview | undefined;
let draftStatus: string | undefined;
let leaveQuestion: { detail?: string; answer: (leave: boolean) => void };
let asking = false;
const openAnswers = vi.fn();

vi.mock('@/hooks/use-media-query', () => ({ useMediaQuery: () => wide }));
vi.mock('@/hooks/use-course-points', () => ({
  useCoursePoints: () => ({ points: undefined }),
}));
vi.mock('@/hooks/use-assignment-draft', () => ({
  useAssignmentDraft: () => ({
    source: 'text',
    originalSource: 'text',
    outline,
    valid: true,
    mode: 'visual',
    openedModes: { visual: false, markdown: false },
    openMode: () => {},
    draftStatus,
    openAnswers,
    leaveQuestion: asking ? leaveQuestion : undefined,
  }),
}));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children?: ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
}));
vi.mock('@/components/assignment-panes', () => ({
  sidePanelId: 'side',
  AssignmentPanes: (props: { editor: ReactNode; panel: ReactNode }) => (
    <>
      {props.editor}
      <aside>{props.panel}</aside>
    </>
  ),
}));
vi.mock('@/components/student-pdf', () => ({
  StudentPdf: ({ version }: { version: string }) => <p>Pages of {version}</p>,
}));
vi.mock('@/components/key-preview-dialog', () => ({
  KeyPreviewDialog: ({ open }: { open: boolean }) =>
    open ? <p>Answer key</p> : null,
}));
vi.mock('@/components/assignment-actions', () => ({
  AssignmentActions: () => null,
}));
vi.mock('@/components/import-answers-dialog', () => ({
  ImportAnswersButton: () => null,
}));
vi.mock('@/components/key-save-notice', () => ({ KeySaveNotice: () => null }));
vi.mock('@/components/add-standard-rubrics', () => ({
  AddStandardRubricsDialog: () => null,
}));
vi.mock('@/components/duplicate-assignment-dialog', () => ({
  DuplicateAssignmentDialog: () => null,
  useDuplicableAssignment: () => undefined,
}));

const { AssignmentEditor } = await import('./assignment-editor');

let root: Root;
let container: HTMLDivElement;

const panel = () => container.querySelector('aside')!.textContent;

function render(
  saved = false,
  view: EditorView = 'full',
  versionsWithOwnPdf: string[] = []
) {
  act(() =>
    root.render(
      saved ? (
        <AssignmentEditor
          view={view}
          assignmentId="a1"
          initialSource="text"
          overview={{
            assignment: { id: 'a1', title: 'Quiz' } as never,
            qa: preview,
            versionsWithOwnPdf,
          }}
        />
      ) : (
        <AssignmentEditor />
      )
    )
  );
}

function press(name: string) {
  const button = [...container.querySelectorAll('button')].find(
    (item) => (item.getAttribute('aria-label') ?? item.textContent) === name
  )!;
  act(() => button.click());
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  wide = true;
  outline = preview;
  draftStatus = undefined;
  asking = false;
  leaveQuestion = { answer: vi.fn() };
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

it('shows the PDF beside a new assignment; Preview hides and shows it', () => {
  render();
  expect(panel()).toContain('Pages of A');
  press('Preview');
  expect(panel()).toBe('');
  press('Preview');
  expect(panel()).toContain('Pages of A');
  press('Close PDF preview');
  expect(panel()).toBe('');
  expect(container.textContent).not.toContain('Answer key');
});

it('says what will appear before there is a question', () => {
  outline = undefined;
  render();
  expect(panel()).toContain('once the assignment has a question');
});

it('shows the first version of an assignment with versions', () => {
  outline = {
    ...preview,
    document: { ...preview.document, versions: ['B', 'C'] },
  };
  render();
  expect(panel()).toContain('Pages of B');
});

it('leaves the PDF closed on a narrow screen until asked', () => {
  wide = false;
  render();
  expect(panel()).toBe('');
  press('Preview');
  expect(panel()).toContain('Pages of A');
});

it('goes back to the first Create assignment screen', () => {
  render();
  const back = [...container.querySelectorAll('a')].find(
    (link) => link.textContent === 'Back'
  );
  expect(back?.getAttribute('href')).toBe('/assignments/new');
});

it('keeps the answer key as the Preview of a saved assignment, without Back', () => {
  render(true);
  expect(panel()).toBe('');
  expect(container.textContent).not.toContain('Back');
  press('Preview');
  expect(container.textContent).toContain('Answer key');
  expect(panel()).toBe('');
});

it('says quietly that the draft is kept, or loudly that it cannot be', () => {
  draftStatus = 'kept';
  render();
  const note = [...container.querySelectorAll('p')].find(
    (item) => item.textContent === 'Draft kept on this computer'
  );
  // Not announced by screen readers while typing.
  expect(note?.closest('[role], [aria-live]')).toBeNull();
  draftStatus = 'unavailable';
  render();
  expect(container.querySelector('[role="alert"]')?.textContent).toContain(
    'cannot be kept'
  );
  draftStatus = 'conflict';
  render();
  expect(container.querySelector('[role="alert"]')?.textContent).toContain(
    'Another window'
  );
});

it('asks on the page before changes are thrown away', () => {
  asking = true;
  render();
  expect(document.body.textContent).toContain('Discard unsaved changes?');
  const discard = [...document.body.querySelectorAll('button')].find(
    (item) => item.textContent === 'Discard'
  )!;
  act(() => discard.click());
  expect(leaveQuestion.answer).toHaveBeenCalledWith(true);
});

it('colors the buttons of the Questions view only', () => {
  render();
  expect(container.querySelector('.gc-colored-buttons')).not.toBeNull();
  render(true, 'questions');
  expect(container.querySelector('.gc-colored-buttons')).not.toBeNull();
  render(true);
  expect(container.querySelector('.gc-colored-buttons')).toBeNull();
});

it('Questions of a saved assignment has the PDF and the way to the answers', () => {
  render(true, 'questions');
  expect(container.querySelector('h1')?.textContent).toBe('Questions');
  expect(panel()).toContain('Pages of A');
  press('Add answers & rubric');
  expect(openAnswers).toHaveBeenCalledOnce();
});

it('Answers & rubric leads back to Questions, except for an uploaded PDF', () => {
  const back = () =>
    [...container.querySelectorAll('a')].find(
      (link) => link.textContent === 'Back to Questions'
    );
  render(true, 'answers');
  expect(container.querySelector('h1')?.textContent).toBe('Answers & rubric');
  expect(back()?.getAttribute('href')).toBe(
    '/assignments/$assignmentId/questions'
  );
  expect(panel()).toBe('');
  render(true, 'full');
  expect(back()).toBeUndefined();
});

it('says that answer boxes move only for an uploaded PDF', () => {
  const note = 'answer box on the PDF moves with it';
  // GraderCraft draws the boxes of its own PDF again on every save.
  render(true, 'questions');
  expect(container.textContent).not.toContain(note);
  render(true, 'full', ['']);
  expect(container.textContent).toContain(note);
});

it('submits its own form when another editor is on the page', () => {
  act(() =>
    root.render(
      <>
        <AssignmentEditor />
        <AssignmentEditor />
      </>
    )
  );
  const forms = [...container.querySelectorAll('form')].map((form) => form.id);
  expect(new Set(forms).size).toBe(2);
  const submits = container.querySelectorAll('button[type="submit"]');
  expect([...submits].map((button) => button.getAttribute('form'))).toEqual(
    forms
  );
});
