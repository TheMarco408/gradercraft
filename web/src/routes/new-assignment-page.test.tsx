// @vitest-environment happy-dom
import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createAssignmentFromTemplate } from '@/api/outline';
import { updateScanSetup } from '@/api/scan-setup';
import {
  deleteNewAssignmentFolder,
  makeNewAssignmentFolder,
  reviewNewAssignment,
  type NewAssignmentFolders,
} from '@/api/new-assignment-folders';
import { startFindingAreas } from '@/lib/find-areas';
import {
  newAssignmentDraftKey,
  readNewAssignmentDraft,
  type NewAssignmentDraftKeeper,
} from '@/lib/new-assignment-draft';
import NewAssignmentPage from './new-assignment-page';

let write = false;
const draftKey = newAssignmentDraftKey(undefined);

let auth: { enabled: boolean; admin: boolean; role?: string };
let answerAreas: 'ask' | 'find' | 'draw';
const navigate = vi.fn();
const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});

vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => auth },
  isInstructor: (status?: { enabled: boolean; role?: string }) =>
    Boolean(status && (!status.enabled || status.role === 'instructor')),
}));
vi.mock('@/api/course-checks', () => ({
  courseChecksQuery: {
    queryKey: ['course-checks'],
    queryFn: async () => ({
      answer_areas: answerAreas,
      check_answer_areas: 'ask',
      check_splits: 'always',
    }),
  },
  updateCourseChecks: vi.fn(),
}));
vi.mock('@/api/outline', () => ({ createAssignmentFromTemplate: vi.fn() }));
// Not the owner: the server refuses the list. An owner's test sets it.
let given: NewAssignmentFolders | null = null;
vi.mock('@/api/new-assignment-folders', () => ({
  newAssignmentFoldersQuery: {
    queryKey: ['new-assignment-folders'],
    queryFn: async () => {
      if (!given) throw new Error('Only the owner');
      return given;
    },
  },
  makeNewAssignmentFolder: vi.fn(),
  reviewNewAssignment: vi.fn(),
  deleteNewAssignmentFolder: vi.fn(),
}));
let canOpenFolders = false;
vi.mock('@/api/server', () => ({
  serverInfoQuery: {
    queryKey: ['server'],
    queryFn: async () => ({
      id: 's',
      can_quit: true,
      can_open_folders: canOpenFolders,
    }),
  },
}));
vi.mock('@/components/folder-intake', () => ({
  FolderIntake: () => <p>From a folder</p>,
}));
vi.mock('@/api/scan-setup', () => ({ updateScanSetup: vi.fn() }));
vi.mock('@/lib/find-areas', () => ({ startFindingAreas: vi.fn() }));
vi.mock('@/router', () => ({
  newAssignmentRoute: { useSearch: () => ({ write }) },
}));
vi.mock('@/components/assignment-editor', () => ({
  AssignmentEditor: ({ keeper }: { keeper: NewAssignmentDraftKeeper }) => (
    <p>Editor with {keeper.initialSource || 'nothing'}</p>
  ),
}));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children: ReactNode }) => <a href="/">{children}</a>,
  useRouter: () => ({ navigate, options: { context: { queryClient } } }),
}));

let root: Root;
let container: HTMLDivElement;

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

async function render() {
  queryClient.clear();
  await act(async () =>
    root.render(
      <QueryClientProvider client={queryClient}>
        <NewAssignmentPage />
      </QueryClientProvider>
    )
  );
  await settle();
}

function type(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    'value'
  )!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

async function chooseTemplate() {
  const input = container.querySelector<HTMLInputElement>(
    'input[aria-label="Template PDF"]'
  )!;
  const file = new File(['%PDF'], 'quiz.pdf', { type: 'application/pdf' });
  Object.defineProperty(input, 'files', { value: [file], configurable: true });
  await act(async () =>
    input.dispatchEvent(new Event('change', { bubbles: true }))
  );
}

const radio = (name: string) =>
  container.querySelector<HTMLInputElement>(
    `input[type="radio"][value="${name}"]`
  )!;

async function create() {
  const button = [...container.querySelectorAll('button')].find(
    (item) => item.textContent === 'Create assignment'
  )!;
  await act(async () => button.click());
  await settle();
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  auth = { enabled: false, admin: false };
  answerAreas = 'ask';
  canOpenFolders = false;
  given = null;
  vi.mocked(makeNewAssignmentFolder).mockReset();
  vi.mocked(reviewNewAssignment).mockReset();
  vi.mocked(deleteNewAssignmentFolder).mockReset();
  write = false;
  localStorage.clear();
  navigate.mockReset();
  vi.mocked(createAssignmentFromTemplate).mockReset();
  vi.mocked(createAssignmentFromTemplate).mockResolvedValue({
    id: 'a1',
    title: 'quiz',
  } as never);
  vi.mocked(updateScanSetup).mockReset();
  vi.mocked(updateScanSetup).mockResolvedValue({} as never);
  vi.mocked(startFindingAreas).mockReset();
  vi.mocked(startFindingAreas).mockResolvedValue({} as never);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('finds the answer areas while creating, then opens the outline', async () => {
  await render();
  expect(radio('find').checked).toBe(true);
  await chooseTemplate();
  await create();
  expect(startFindingAreas).toHaveBeenCalledWith(queryClient, 'a1', '');
  expect(updateScanSetup).not.toHaveBeenCalled();
  expect(navigate).toHaveBeenCalledWith(
    expect.objectContaining({ params: { assignmentId: 'a1' }, search: {} })
  );
});

it("I'll draw them skips the search; the course's draw choice is the default", async () => {
  answerAreas = 'draw';
  await render();
  expect(radio('draw').checked).toBe(true);
  await chooseTemplate();
  await create();
  expect(startFindingAreas).not.toHaveBeenCalled();
  expect(navigate).toHaveBeenCalledWith(
    expect.objectContaining({ search: {} })
  );
});

it('a search that cannot start is offered again on the outline', async () => {
  vi.mocked(startFindingAreas).mockRejectedValue(new Error('no'));
  await render();
  await chooseTemplate();
  await create();
  expect(navigate).toHaveBeenCalledWith(
    expect.objectContaining({ search: { areas: 'choose' } })
  );
});

it('saves the pages per student and the split checks for this assignment', async () => {
  await render();
  await chooseTemplate();
  await act(async () =>
    type(
      container.querySelector<HTMLInputElement>('input[type="number"]')!,
      '3'
    )
  );
  await act(async () => radio('skip_when_clean').click());
  await create();
  expect(updateScanSetup).toHaveBeenCalledWith('a1', {
    pages_per_student: { '': 3 },
    check_splits: 'skip_when_clean',
  });
});

it('an instructor who is not an admin sees no scan settings', async () => {
  auth = { enabled: true, admin: false, role: 'instructor' };
  await render();
  expect(container.querySelector('input[type="number"]')).toBeNull();
  expect(radio('skip_when_clean')).toBeNull();
  expect(radio('find')).not.toBeNull();
});

it('the person at the server sees From a folder first; the upload form opens on request', async () => {
  canOpenFolders = true;
  await render();
  expect(container.textContent).toContain('From a folder');
  expect(
    container.querySelector('input[aria-label="Template PDF"]')
  ).toBeNull();
  const upload = [...container.querySelectorAll('button')].find(
    (item) => item.textContent === 'Upload a PDF'
  )!;
  await act(async () => upload.click());
  await chooseTemplate();
  await create();
  expect(createAssignmentFromTemplate).toHaveBeenCalled();
});

it('tells a grader that only instructors can create assignments', async () => {
  auth = { enabled: true, admin: false, role: 'grader' };
  await render();
  expect(container.textContent).toContain(
    'Only instructors can create assignments.'
  );
  expect(
    container.querySelector('input[aria-label="Template PDF"]')
  ).toBeNull();
});

function keepDraft(source = '---\ntitle: Quiz 3\n---\n') {
  localStorage.setItem(
    draftKey,
    JSON.stringify({
      format: 1,
      source,
      changedAt: new Date().toISOString(),
    })
  );
}

/** Press a button, also one in a dialog outside the page. */
async function press(name: string) {
  const button = [...document.body.querySelectorAll('button')].find(
    (item) => item.textContent === name
  )!;
  await act(async () => button.click());
  await settle();
}

it.each([false, true])(
  'offers a kept draft on the start page (folders: %s) and continues it',
  async (folders) => {
    canOpenFolders = folders;
    keepDraft();
    await render();
    expect(container.textContent).toContain('Quiz 3');
    expect(container.textContent).toContain('Last changed just now');
    await press('Continue your draft');
    expect(navigate).toHaveBeenCalledWith({
      to: '/assignments/new',
      search: { write: true },
    });
    write = true;
    await act(async () =>
      root.render(
        <QueryClientProvider client={queryClient}>
          <NewAssignmentPage />
        </QueryClientProvider>
      )
    );
    expect(container.textContent).toContain('Editor with ---\ntitle: Quiz 3');
  }
);

it('asks before Start over deletes the draft', async () => {
  keepDraft();
  await render();
  await press('Start over');
  expect(document.body.textContent).toContain('Delete this draft?');
  await press('Cancel');
  expect(readNewAssignmentDraft(draftKey)).not.toBeNull();
  await press('Start over');
  await press('Delete draft');
  expect(readNewAssignmentDraft(draftKey)).toBeNull();
  expect(container.textContent).not.toContain('Continue your draft');
});

it('never opens a blank editor over a draft without asking', async () => {
  write = true;
  keepDraft();
  await render();
  expect(container.textContent).not.toContain('Editor with');
  await press('Continue your draft');
  expect(container.textContent).toContain('Quiz 3');
  expect(container.textContent).toContain('Editor with');
  expect(readNewAssignmentDraft(draftKey)).not.toBeNull();
});

it('starts blank after Start over while writing, or without a draft', async () => {
  write = true;
  keepDraft();
  await render();
  await press('Start over');
  await press('Delete draft');
  expect(container.textContent).toBe('Editor with nothing');
});

const ASSISTANT = 'Copy a PDF with your AI assistant';
const COPIED = '---\ntitle: Old quiz\n---\n\n- (4 points) Why?\n';

/** What the server lists for the owner: these PDFs, by whether the assistant
 * is done with each. */
function givenPdfs(...done: boolean[]): NewAssignmentFolders {
  return {
    folders: done.map((has_key, index) => ({
      name: `cs1-old-quiz-${index}-ai-new-assignment`,
      path: `/courses/cs1-old-quiz-${index}-ai-new-assignment`,
      title: `Old quiz ${index}`,
      made: '2026-12-25T10:00:00+00:00',
      has_key,
    })),
    assistant_fenced: true,
    prompt: 'Read AGENTS.md.',
  };
}

function reviewed(warnings: string[] = []) {
  return {
    title: 'Old quiz',
    qa_markdown: COPIED,
    errors: [],
    warnings,
    questions: 1,
    total_points: 4,
  };
}

async function renderAssistant() {
  canOpenFolders = true;
  await render();
  await press(ASSISTANT);
}

const button = (name: string) =>
  [...document.body.querySelectorAll('button')].find(
    (item) => item.textContent === name
  );

async function givePdf(name = 'Old quiz.pdf') {
  const input = container.querySelector<HTMLInputElement>(
    'input[aria-label="Blank assignment PDF"]'
  )!;
  const file = new File(['%PDF'], name, { type: 'application/pdf' });
  Object.defineProperty(input, 'files', { value: [file], configurable: true });
  await act(async () =>
    input.dispatchEvent(new Event('change', { bubbles: true }))
  );
  await settle();
  return file;
}

it('offers the assistant only to the owner at the server', async () => {
  canOpenFolders = true;
  await render();
  expect(button(ASSISTANT)).toBeUndefined();
  expect(button('Upload a PDF')).toBeDefined();
  given = givenPdfs();
  canOpenFolders = false;
  await render();
  expect(button(ASSISTANT)).toBeUndefined();
  canOpenFolders = true;
  await render();
  expect(button(ASSISTANT)).toBeDefined();
});

it('gives a PDF to the assistant and shows how to start it', async () => {
  given = givenPdfs();
  vi.mocked(makeNewAssignmentFolder).mockImplementation(async () => {
    given = givenPdfs(false);
    return given.folders[0];
  });
  await renderAssistant();
  expect(container.textContent).toContain("never a student's paper");
  await givePdf('notes.txt');
  expect(container.textContent).toContain('Choose a PDF file.');
  expect(makeNewAssignmentFolder).not.toHaveBeenCalled();
  const file = await givePdf();
  expect(makeNewAssignmentFolder).toHaveBeenCalledWith(
    file,
    false,
    expect.any(Function)
  );
  expect(container.textContent).toContain(
    "cd '/courses/cs1-old-quiz-0-ai-new-assignment' && claude"
  );
  expect(container.textContent).toContain('Read AGENTS.md.');
  expect(button('Open the result')!.disabled).toBe(true);
  expect(container.textContent).toContain('has not written the result');

  // The assistant finished while the teacher was in its window.
  given = givenPdfs(true);
  await act(async () => window.dispatchEvent(new Event('focus')));
  await settle();
  expect(button('Open the result')!.disabled).toBe(false);
});

it('warns before a PDF goes to an assistant that is not fenced in', async () => {
  given = { ...givenPdfs(), assistant_fenced: false };
  vi.mocked(makeNewAssignmentFolder).mockResolvedValue({} as never);
  await renderAssistant();
  const file = await givePdf();
  expect(makeNewAssignmentFolder).not.toHaveBeenCalled();
  await press('Prepare it anyway');
  expect(makeNewAssignmentFolder).toHaveBeenCalledWith(
    file,
    true,
    expect.any(Function)
  );
});

it('opens a clean result in the editor at once', async () => {
  given = givenPdfs(true);
  vi.mocked(reviewNewAssignment).mockResolvedValue(reviewed());
  await renderAssistant();
  await press('Open the result');
  expect(navigate).toHaveBeenCalledWith({
    to: '/assignments/new',
    search: { write: true },
  });
  write = true;
  await act(async () =>
    root.render(
      <QueryClientProvider client={queryClient}>
        <NewAssignmentPage />
      </QueryClientProvider>
    )
  );
  expect(container.textContent).toContain(`Editor with ${COPIED}`);
});

it('shows the warnings before the result opens', async () => {
  given = givenPdfs(true);
  vi.mocked(reviewNewAssignment).mockResolvedValue(
    reviewed(['q1 has no correct answer'])
  );
  await renderAssistant();
  await press('Open the result');
  expect(document.body.textContent).toContain('q1 has no correct answer');
  expect(document.body.textContent).toContain('1 question, 4 points');
  expect(readNewAssignmentDraft(draftKey)).toBeNull();
  await press('Open in the editor');
  expect(readNewAssignmentDraft(draftKey)?.source).toBe(COPIED);
  expect(navigate).toHaveBeenCalled();
});

it('asks before the result replaces an unfinished assignment', async () => {
  given = givenPdfs(true);
  vi.mocked(reviewNewAssignment).mockResolvedValue(reviewed());
  keepDraft();
  await renderAssistant();
  await press('Open the result');
  expect(document.body.textContent).toContain(
    'Replace your unfinished assignment?'
  );
  expect(document.body.textContent).toContain('“Quiz 3” is not created yet');
  await press('Cancel');
  expect(readNewAssignmentDraft(draftKey)?.source).toContain('Quiz 3');
  expect(navigate).not.toHaveBeenCalled();
  await press('Open the result');
  await press('Replace it and open');
  expect(readNewAssignmentDraft(draftKey)?.source).toBe(COPIED);
  expect(navigate).toHaveBeenCalled();
});

it('never replaces a draft that another window stored meanwhile', async () => {
  given = givenPdfs(true);
  vi.mocked(reviewNewAssignment).mockResolvedValue(reviewed(['Look']));
  await renderAssistant();
  await press('Open the result');
  // Stored without the event that would update the question.
  keepDraft();
  await press('Open in the editor');
  expect(readNewAssignmentDraft(draftKey)?.source).toContain('Quiz 3');
  expect(container.textContent).toContain('changed in another window');
  expect(navigate).not.toHaveBeenCalled();
});

it('shows the mistakes of a result and does not open it', async () => {
  given = givenPdfs(true);
  vi.mocked(reviewNewAssignment).mockResolvedValue({
    ...reviewed(),
    qa_markdown: null,
    errors: ['Picture images/a.png: there is no such file.'],
  });
  await renderAssistant();
  await press('Open the result');
  expect(container.textContent).toContain('Picture images/a.png');
  expect(navigate).not.toHaveBeenCalled();
  expect(readNewAssignmentDraft(draftKey)).toBeNull();
});

it('lists every PDF given before, and deletes one after a second press', async () => {
  given = givenPdfs(false, true);
  canOpenFolders = true;
  await render();
  expect(container.textContent).toContain('You gave your assistant 2 PDFs.');
  await press(ASSISTANT);
  expect(container.textContent).toContain('Old quiz 0');
  expect(container.textContent).toContain('Old quiz 1');
  vi.mocked(deleteNewAssignmentFolder).mockImplementation(async () => {
    given = givenPdfs(false);
  });
  const buttons = [...container.querySelectorAll('button')].filter(
    (item) => item.textContent === 'Delete folder'
  );
  await act(async () => buttons[1].click());
  expect(deleteNewAssignmentFolder).not.toHaveBeenCalled();
  await press('Really delete the folder?');
  expect(deleteNewAssignmentFolder).toHaveBeenCalledWith(
    'cs1-old-quiz-1-ai-new-assignment'
  );
  expect(container.textContent).not.toContain('Old quiz 1');
});
