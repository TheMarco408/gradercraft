// @vitest-environment happy-dom
import { act, useState } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { folderCheckQuery } from '@/api/course-storage';
import { browseFolder } from '@/api/folder-intake';
import { CourseFolderField } from './course-folder-field';

let canOpen = true;
vi.mock('@/api/server', () => ({
  serverInfoQuery: {
    queryKey: ['server'],
    queryFn: async () => ({ can_open_folders: canOpen }),
  },
}));
vi.mock('@/api/folder-intake', () => ({ browseFolder: vi.fn() }));
vi.mock('@/api/course-storage', () => ({
  suggestedFolderQuery: () => ({
    queryKey: ['suggest'],
    queryFn: async () => ({
      path: '/h/GraderCraft/cs-101',
      folder: '~/GraderCraft/cs-101',
    }),
  }),
  folderCheckQuery: vi.fn((path: string) => ({
    queryKey: ['check', path],
    queryFn: async () =>
      path.includes('app')
        ? {
            path,
            folder: path,
            problem: 'That folder is inside GraderCraft’s own folder.',
          }
        : path.includes('Dropbox')
          ? { path, folder: path, warning: 'This folder is synced by Dropbox.' }
          : { path, folder: path },
  })),
}));

const draft = { number: 'CS 101', name: 'Intro', term: null, year: null };
let root: Root;
let container: HTMLDivElement;

async function settle() {
  for (let i = 0; i < 8; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 20));
    });
}

function Harness({ onFolder }: { onFolder?: (folder: string | null) => void }) {
  const [folder, setFolder] = useState<string | null>(null);
  return (
    <CourseFolderField
      draft={draft}
      folder={folder}
      readOnly={false}
      onFolder={(next) => {
        setFolder(next);
        onFolder?.(next);
      }}
    />
  );
}

async function show(onFolder?: (folder: string | null) => void) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <Harness onFolder={onFolder} />
      </QueryClientProvider>
    )
  );
  await settle();
}

const button = (label: string) =>
  [...container.querySelectorAll('button')].find((item) =>
    item.textContent?.includes(label)
  );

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

it('shows the default folder with a Change button', async () => {
  await show();
  expect(container.textContent).toContain('~/GraderCraft/cs-101');
  expect(button('Change…')).toBeTruthy();
});

it('is hidden from anyone who is not at the server computer', async () => {
  canOpen = false;
  await show();
  expect(container.textContent).toBe('');
});

it('uses the folder chosen in the window and can go back to the default', async () => {
  vi.mocked(browseFolder).mockResolvedValue('/h/Teaching/cs101');
  await show();
  await act(async () => button('Change…')!.click());
  await settle();
  expect(browseFolder).toHaveBeenCalledWith('/h/GraderCraft/cs-101', 'course');
  expect(container.textContent).toContain('/h/Teaching/cs101');
  await act(async () => button('Use default')!.click());
  await settle();
  expect(container.textContent).toContain('~/GraderCraft/cs-101');
});

it('says why a folder is refused, and warns about cloud folders', async () => {
  vi.mocked(browseFolder).mockResolvedValueOnce('/h/app/c');
  await show();
  await act(async () => button('Change…')!.click());
  await settle();
  expect(container.querySelector('[role=alert]')?.textContent).toContain(
    'own folder'
  );
  vi.mocked(browseFolder).mockResolvedValueOnce('/h/Dropbox/c');
  await act(async () => button('Change…')!.click());
  await settle();
  expect(container.querySelector('[role=alert]')).toBeNull();
  expect(container.querySelector('[role=status]')?.textContent).toContain(
    'Dropbox'
  );
  expect(folderCheckQuery).toHaveBeenCalled();
});
