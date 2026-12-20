// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { moveCourse, setDefaultCourseFolder } from '@/api/course-storage';
import { browseFolder } from '@/api/folder-intake';
import { CourseStorageSettings } from './course-storage-settings';

let canOpen = true;
vi.mock('@/api/server', () => ({
  serverInfoQuery: {
    queryKey: ['server'],
    queryFn: async () => ({ can_open_folders: canOpen }),
  },
}));
vi.mock('@/api/folder-intake', () => ({ browseFolder: vi.fn() }));
vi.mock('@/api/help', () => ({
  courseStorageQuery: (id: string) => ({
    queryKey: ['storage', id],
    queryFn: async () => ({ folder: '~/GraderCraft/cs-101' }),
  }),
}));
vi.mock('@/api/workspace', () => ({
  coursesQuery: { queryKey: ['workspaces'] },
}));
vi.mock('@/api/course-storage', () => ({
  courseStorageSettingQuery: {
    queryKey: ['course-storage'],
    queryFn: async () => ({
      folder: '~/GraderCraft',
      path: '/h/GraderCraft',
      is_default: true,
      warning: null,
    }),
  },
  folderCheckQuery: (path: string) => ({
    queryKey: ['check', path],
    queryFn: async () =>
      path.includes('inside')
        ? {
            path,
            folder: path,
            problem: 'That folder holds, or is inside, another course.',
          }
        : { path, folder: path },
  }),
  setDefaultCourseFolder: vi.fn(),
  moveCourse: vi.fn(),
}));

let root: Root;
let container: HTMLDivElement;
const course = { id: 'c1', number: 'CS 101' };

async function settle() {
  for (let i = 0; i < 8; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 10));
    });
}

const find = (label: string) =>
  [...document.querySelectorAll('button')].find((item) =>
    item.textContent?.includes(label)
  );

const exact = (label: string) =>
  [...document.querySelectorAll('button')].find(
    (item) =>
      item.textContent?.trim() === label ||
      item.textContent?.trim() === label + 'Moving…'
  );

async function show() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <CourseStorageSettings course={course} />
      </QueryClientProvider>
    )
  );
  await settle();
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.clearAllMocks();
  canOpen = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('is hidden from anyone who is not at the server computer', async () => {
  canOpen = false;
  await show();
  expect(container.textContent).toBe('');
});

it('shows where new courses and this course are, and changes the default', async () => {
  vi.mocked(browseFolder).mockResolvedValue('/h/Semester');
  vi.mocked(setDefaultCourseFolder).mockResolvedValue({
    folder: '/h/Semester',
    path: '/h/Semester',
    is_default: false,
  } as never);
  await show();
  expect(container.textContent).toContain('~/GraderCraft');
  expect(container.textContent).toContain('~/GraderCraft/cs-101');
  await act(async () => find('Change…')!.click());
  await settle();
  expect(browseFolder).toHaveBeenCalledWith('/h/GraderCraft', 'courses');
  expect(setDefaultCourseFolder).toHaveBeenCalledWith('/h/Semester');
  expect(container.textContent).toContain('/h/Semester');
});

it('moves the course only to a folder that passes the checks', async () => {
  vi.mocked(moveCourse).mockResolvedValue({} as never);
  await show();
  await act(async () => find('Move course…')!.click());
  await settle();
  expect(exact('Move course')!.hasAttribute('disabled')).toBe(true);

  vi.mocked(browseFolder).mockResolvedValueOnce('/h/inside');
  await act(async () => find('Choose…')!.click());
  await settle();
  expect(document.body.textContent).toContain('another course');
  expect(exact('Move course')!.hasAttribute('disabled')).toBe(true);

  vi.mocked(browseFolder).mockResolvedValueOnce('/h/Elsewhere');
  await act(async () => find('Choose…')!.click());
  await settle();
  const confirm = exact('Move course')!;
  expect(confirm.hasAttribute('disabled')).toBe(false);
  await act(async () => confirm.click());
  await settle();
  expect(moveCourse).toHaveBeenCalledWith('c1', '/h/Elsewhere');
});
