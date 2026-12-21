// @vitest-environment happy-dom
import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createAssignmentFromTemplate } from '@/api/outline';
import { updateScanSetup } from '@/api/scan-setup';
import { startFindingAreas } from '@/lib/find-areas';
import NewAssignmentPage from './new-assignment-page';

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
  newAssignmentRoute: { useSearch: () => ({ write: false }) },
}));
vi.mock('@/components/assignment-editor', () => ({
  AssignmentEditor: () => null,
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
