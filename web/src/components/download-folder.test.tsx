// @vitest-environment happy-dom
/** Checks what the More menu's "Download folder…" says, at the computer
 * running GraderCraft and from another one. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  downloadAssignmentZip,
  saveAssignmentFolder,
} from '@/api/assignment-folder';
import { useDownloadFolder } from './download-folder';

const state = vi.hoisted(() => ({ here: true, versions: [''] }));

vi.mock('@/api/server', () => ({
  serverInfoQuery: {
    queryKey: ['server'],
    queryFn: async () => ({ can_open_folders: state.here }),
  },
}));
vi.mock('@/api/outline', () => ({
  outlineQuery: () => ({
    queryKey: ['outline'],
    queryFn: async () => ({ versions: state.versions }),
  }),
}));
vi.mock('@/api/assignment-folder', () => ({
  blankPdfUrl: (id: string, version: string) => `/blank/${id}/${version}`,
  saveAssignmentFolder: vi.fn(),
  downloadAssignmentZip: vi.fn(),
}));
// The real item only works inside an open menu.
vi.mock('./ui/dropdown-menu', () => ({
  DropdownMenuItem: ({
    children,
    onClick,
  }: {
    children: React.ReactNode;
    onClick: () => void;
  }) => (
    <button type="button" onClick={onClick}>
      {children}
    </button>
  ),
}));

function Menu() {
  const { item, dialog } = useDownloadFolder(
    { id: 'a1', title: 'Quiz 3' },
    true
  );
  return (
    <>
      {item}
      {dialog}
    </>
  );
}

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  state.here = true;
  state.versions = [''];
  vi.mocked(saveAssignmentFolder).mockReset();
  vi.mocked(downloadAssignmentZip).mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  act(() =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <Menu />
      </QueryClientProvider>
    )
  );
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
  document.body.innerHTML = '';
});

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

const button = (name: string) =>
  [...document.querySelectorAll('button')].find(
    (item) => item.textContent?.trim() === name
  )!;

/** Opens the window that asks what to include. */
async function ask() {
  await act(async () => button('Download folder…').click());
  await settle();
}

async function choose() {
  await ask();
  await act(async () => button('Download').click());
  await settle();
}

it('asks first, and shows the PDF that would be saved', async () => {
  await ask();
  expect(saveAssignmentFolder).not.toHaveBeenCalled();
  const box = document.querySelector('[role="checkbox"]')!;
  expect(box.getAttribute('aria-checked')).toBe('true');
  const link = [...document.querySelectorAll('a')].find(
    (item) => item.textContent === 'View PDF'
  )!;
  expect(link.getAttribute('href')).toBe('/blank/a1/');
  expect(document.body.textContent).toContain('unsaved changes will not be');
});

it('has a PDF to view for each version', async () => {
  state.versions = ['A', 'B'];
  await ask();
  expect(
    [...document.querySelectorAll('a')].map((item) => item.textContent)
  ).toEqual(['View version A', 'View version B']);
});

it('leaves the PDF out when its box is cleared', async () => {
  vi.mocked(saveAssignmentFolder).mockResolvedValue({
    path: '/t/Quiz 3',
    name: '/t/Quiz 3',
    problems: [],
  });
  await ask();
  await act(async () =>
    document.querySelector<HTMLElement>('[role="checkbox"]')!.click()
  );
  await act(async () => button('Download').click());
  await settle();
  expect(saveAssignmentFolder).toHaveBeenCalledWith('a1', false, undefined);
});

it('says where the folder was saved and what was left out', async () => {
  vi.mocked(saveAssignmentFolder).mockResolvedValue({
    path: '/Users/ana/Documents/Quiz 3',
    name: 'Documents/Quiz 3',
    problems: ['The formula sheet is missing and was not included.'],
  });
  await choose();
  expect(saveAssignmentFolder).toHaveBeenCalledWith('a1', true, undefined);
  expect(document.body.textContent).toContain('Saved to Documents/Quiz 3');
  expect(document.body.textContent).toContain(
    'The formula sheet is missing and was not included.'
  );
});

it('returns to the question when the folder window is closed', async () => {
  vi.mocked(saveAssignmentFolder).mockResolvedValue({
    path: null,
    name: '',
    problems: [],
  });
  await choose();
  expect(document.body.textContent).not.toContain('Saved to');
  expect(button('Download')).toBeTruthy();
});

it('offers typing a folder when no window can be shown', async () => {
  vi.mocked(saveAssignmentFolder).mockRejectedValueOnce(
    new Error('The folder window could not open.')
  );
  await choose();
  expect(document.body.textContent).toContain(
    'The folder window could not open.'
  );
  const input = document.querySelector(
    'input[placeholder]'
  ) as HTMLInputElement;
  vi.mocked(saveAssignmentFolder).mockResolvedValue({
    path: '/t/Quiz 3',
    name: '/t/Quiz 3',
    problems: [],
  });
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value'
    )!.set!.call(input, '/t');
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await act(async () => button('Save there').click());
  await settle();
  expect(saveAssignmentFolder).toHaveBeenLastCalledWith('a1', true, '/t');
  expect(document.body.textContent).toContain('Saved to /t/Quiz 3');
});

it('downloads a zip on another computer', async () => {
  state.here = false;
  vi.mocked(downloadAssignmentZip).mockResolvedValue({
    blob: new Blob(['zip']),
    problems: [],
  });
  const click = vi
    .spyOn(HTMLAnchorElement.prototype, 'click')
    .mockImplementation(() => undefined);
  await choose();
  expect(saveAssignmentFolder).not.toHaveBeenCalled();
  expect(click).toHaveBeenCalled();
  expect(document.body.textContent).toContain('.zip file');
  click.mockRestore();
});
