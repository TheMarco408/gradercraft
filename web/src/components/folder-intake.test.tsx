// @vitest-environment happy-dom
import { act, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  browseFolder,
  createFromFolderKey,
  folderFile,
  scanFolder,
} from '@/api/folder-intake';
import { createAssignmentFromTemplate, replaceTemplate } from '@/api/outline';
import { importRoster, previewRosterImport } from '@/api/roster';
import { uploadScan } from '@/api/scans';
import { startFindingAreas } from '@/lib/find-areas';
import { FolderIntake, assignKind } from './folder-intake';

const navigate = vi.fn();
const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});

vi.mock('@/api/folder-intake', () => ({
  browseFolder: vi.fn(),
  createFromFolderKey: vi.fn(),
  scanFolder: vi.fn(),
  folderFile: vi.fn(),
}));
vi.mock('@/api/outline', () => ({
  createAssignmentFromTemplate: vi.fn(),
  replaceTemplate: vi.fn(),
}));
vi.mock('@/api/queries', () => ({
  assignmentsQuery: { queryKey: ['assignments'] },
}));
vi.mock('@/api/roster', () => ({
  previewRosterImport: vi.fn(),
  importRoster: vi.fn(),
}));
vi.mock('@/api/scans', () => ({ uploadScan: vi.fn() }));
vi.mock('@/api/assignment-styles', () => ({ importAssignmentStyle: vi.fn() }));
vi.mock('@/hooks/use-course-checks', () => ({
  useCourseChecks: () => ({ checks: { answer_areas: 'find' }, admin: true }),
}));
vi.mock('@/lib/find-areas', () => ({
  startFindingAreas: vi.fn(),
  areasAfterTemplate: vi.fn(async () => 'find'),
}));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children: ReactNode }) => <a href="/">{children}</a>,
  useRouter: () => ({ navigate, options: { context: { queryClient } } }),
}));

let root: Root;
let container: HTMLDivElement;

async function settle() {
  for (let i = 0; i < 6; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

function type(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    'value'
  )!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

const button = (label: string) =>
  [...container.querySelectorAll('button')].find(
    (item) => item.textContent?.trim() === label
  )!;

async function lookIn(
  files: { name: string; kind: string; detail?: string }[]
) {
  vi.mocked(scanFolder).mockResolvedValue({
    path: '/t/Quiz 3',
    name: 'Quiz 3',
    truncated: false,
    files: files.map((item) => ({ size: 1, detail: '', ...item })),
  } as never);
  await act(async () =>
    root.render(
      <QueryClientProvider client={queryClient}>
        <FolderIntake />
      </QueryClientProvider>
    )
  );
  const input = container.querySelector<HTMLInputElement>('input')!;
  await act(async () => type(input, '/t/Quiz 3'));
  await pressEnter(input);
  await settle();
}

/** Presses Enter in a field, as a person does: a keydown with the Enter key. */
async function pressEnter(input: HTMLInputElement) {
  await act(async () => {
    input.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })
    );
  });
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.clearAllMocks();
  vi.mocked(folderFile).mockImplementation(
    async (_path, name, type) => new File(['x'], name, { type })
  );
  vi.mocked(createAssignmentFromTemplate).mockResolvedValue({
    id: 'a1',
  } as never);
  vi.mocked(createFromFolderKey).mockResolvedValue({
    id: 'a2',
    title: 'Quiz 3',
    picture_problems: [],
  });
  vi.mocked(replaceTemplate).mockResolvedValue({} as never);
  vi.mocked(previewRosterImport).mockResolvedValue({
    fingerprint: 'f',
  } as never);
  vi.mocked(startFindingAreas).mockResolvedValue({} as never);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('a one-of kind moves: choosing a second blank clears the first', () => {
  expect(
    assignKind({ 'a.pdf': 'blank', 'b.pdf': 'scan' }, 'b.pdf', 'blank')
  ).toEqual({ 'a.pdf': 'other', 'b.pdf': 'blank' });
  expect(
    assignKind({ 'a.pdf': 'scan', 'b.pdf': 'other' }, 'b.pdf', 'scan')
  ).toEqual({ 'a.pdf': 'scan', 'b.pdf': 'scan' });
});

it('creates from the blank PDF, adds the roster and uploads each scan', async () => {
  await lookIn([
    { name: 'quiz3.pdf', kind: 'blank' },
    { name: 'roster.csv', kind: 'roster' },
    { name: 'scan1.pdf', kind: 'scan' },
    { name: 'scan2.pdf', kind: 'scan' },
  ]);
  expect(container.textContent).toContain('quiz3.pdf');
  expect(
    container.querySelector<HTMLInputElement>('input[maxlength="200"]')!.value
  ).toBe('quiz3');
  await act(async () => button('Create assignment').click());
  await settle();
  expect(createAssignmentFromTemplate).toHaveBeenCalledWith(
    'quiz3',
    expect.any(File)
  );
  expect(startFindingAreas).toHaveBeenCalledWith(queryClient, 'a1', '');
  expect(importRoster).toHaveBeenCalledTimes(1);
  expect(uploadScan).toHaveBeenCalledTimes(2);
  expect(navigate).toHaveBeenCalledWith(
    expect.objectContaining({ params: { assignmentId: 'a1' } })
  );
});

it('an answer key makes the assignment, and the blank PDF becomes its template', async () => {
  await lookIn([
    { name: 'quiz3.pdf', kind: 'blank' },
    { name: 'qa.md', kind: 'answer_key' },
  ]);
  await act(async () => button('Create assignment').click());
  await settle();
  expect(createFromFolderKey).toHaveBeenCalledWith('/t/Quiz 3', 'qa.md');
  expect(createAssignmentFromTemplate).not.toHaveBeenCalled();
  expect(replaceTemplate).toHaveBeenCalledWith('a2', '', expect.any(File));
  expect(navigate).toHaveBeenCalled();
});

it('a picture that could not be brought in is named', async () => {
  vi.mocked(createFromFolderKey).mockResolvedValue({
    id: 'a2',
    title: 'Quiz 3',
    picture_problems: ['Picture a.png: That file is not in the folder.'],
  });
  await lookIn([{ name: 'qa.md', kind: 'answer_key' }]);
  await act(async () => button('Create assignment').click());
  await settle();
  expect(navigate).not.toHaveBeenCalled();
  expect(container.textContent).toContain('Picture a.png');
});

it('a failed scan upload is reported and the assignment is kept', async () => {
  vi.mocked(uploadScan).mockRejectedValue(new Error('too big'));
  await lookIn([
    { name: 'quiz3.pdf', kind: 'blank' },
    { name: 'scan1.pdf', kind: 'scan' },
  ]);
  await act(async () => button('Create assignment').click());
  await settle();
  expect(navigate).not.toHaveBeenCalled();
  expect(container.textContent).toContain('Scan scan1.pdf: too big');
  expect(container.textContent).toContain('Open the assignment');
});

it('with neither a blank PDF nor an answer key, nothing can be created', async () => {
  await lookIn([{ name: 'roster.csv', kind: 'roster' }]);
  expect(button('Create assignment').disabled).toBe(true);
});

it('Look in folder is gone; Choose folder is the first button in the row', async () => {
  await act(async () =>
    root.render(
      <QueryClientProvider client={queryClient}>
        <FolderIntake />
      </QueryClientProvider>
    )
  );
  const labels = [...container.querySelectorAll('button')].map((item) =>
    item.textContent?.trim()
  );
  expect(labels).not.toContain('Look in folder');
  expect(container.querySelector('form button[type="submit"]')).toBeNull();
  const input = container.querySelector<HTMLInputElement>('input')!;
  expect(input.parentElement!.firstElementChild).toBe(button('Choose folder…'));
  expect(container.textContent).toContain(
    "Or paste the folder's path and press Enter."
  );
});

it('Enter in the path field looks in the typed folder, not the folder window', async () => {
  await lookIn([{ name: 'quiz3.pdf', kind: 'blank' }]);
  expect(scanFolder).toHaveBeenCalledWith('/t/Quiz 3');
  expect(browseFolder).not.toHaveBeenCalled();
  expect(container.textContent).toContain('quiz3.pdf');
});

it('Enter with an empty path looks in nothing', async () => {
  await act(async () =>
    root.render(
      <QueryClientProvider client={queryClient}>
        <FolderIntake />
      </QueryClientProvider>
    )
  );
  await pressEnter(container.querySelector<HTMLInputElement>('input')!);
  await settle();
  expect(scanFolder).not.toHaveBeenCalled();
});

it('a downloaded folder gives each version its own blank assignment', async () => {
  vi.mocked(scanFolder).mockResolvedValue({
    path: '/t/Quiz 3',
    name: 'Quiz 3',
    truncated: false,
    files: [
      { name: 'assignment version A.pdf', kind: 'blank', version: 'A' },
      { name: 'assignment version B.pdf', kind: 'blank', version: 'B' },
      { name: 'answer-key.md', kind: 'answer_key' },
    ].map((item) => ({ size: 1, detail: '', ...item })),
  } as never);
  await act(async () =>
    root.render(
      <QueryClientProvider client={queryClient}>
        <FolderIntake />
      </QueryClientProvider>
    )
  );
  const input = container.querySelector<HTMLInputElement>('input')!;
  await act(async () => type(input, '/t/Quiz 3'));
  await pressEnter(input);
  await settle();
  await act(async () => button('Create assignment').click());
  await settle();
  expect(replaceTemplate).toHaveBeenCalledTimes(2);
  expect(replaceTemplate).toHaveBeenNthCalledWith(
    1,
    'a2',
    'A',
    expect.any(File)
  );
  expect(replaceTemplate).toHaveBeenNthCalledWith(
    2,
    'a2',
    'B',
    expect.any(File)
  );
  expect(startFindingAreas).toHaveBeenCalledWith(queryClient, 'a2', 'B');
});
