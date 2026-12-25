// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ApiError } from '@/api/client';
import {
  applyAnswerImport,
  makeHandwrittenKeyFolder,
  previewAnswerImport,
  previewKeyFolder,
} from '@/api/answer-import';
import { previewFolderImport } from '@/api/assignment-folder';
import { browseFolder } from '@/api/folder-intake';
import type { AnswerImportReview } from '@/lib/answer-import';
import { ImportAnswersButton } from './import-answers-dialog';

const review: AnswerImportReview = {
  source: 'table',
  rows: [
    {
      question_id: 'q1',
      version: null,
      label: '1',
      status: 'new',
      before_answers: [],
      after_answers: ['H2O', 'Water'],
      before_points: 5,
      file_points: 6,
    },
    {
      question_id: 'q2',
      version: null,
      label: '2',
      status: 'changed',
      before_answers: ['A'],
      after_answers: ['B'],
      before_points: 5,
    },
    {
      question_id: 'q3',
      version: null,
      label: '3',
      status: 'unchanged',
      before_answers: ['x'],
      after_answers: ['x'],
      before_points: 5,
    },
    {
      question_id: 'q4',
      version: null,
      label: '4',
      status: 'not_in_file',
      before_answers: ['y'],
      after_answers: ['y'],
      before_points: 5,
    },
  ],
  unmatched: [
    {
      label: '9',
      answers: ['z'],
      points: null,
      reason: 'The assignment has no such question.',
    },
  ],
  problems: [],
};

const server = vi.hoisted(() => ({ folders: true }));
vi.mock('@/api/server', () => ({
  serverInfoQuery: {
    queryKey: ['server'],
    queryFn: async () => ({ can_open_folders: server.folders }),
  },
}));
vi.mock('@/api/assignment-folder', () => ({ previewFolderImport: vi.fn() }));
vi.mock('@/api/folder-intake', () => ({ browseFolder: vi.fn() }));

let root: Root;
let container: HTMLDivElement;
beforeEach(() => {
  server.folders = true;
  vi.mocked(browseFolder).mockReset();
  vi.mocked(previewFolderImport).mockReset();
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(previewAnswerImport).mockReset().mockResolvedValue(review);
  vi.mocked(applyAnswerImport).mockClear();
  mount();
});

/** Show the button with its own, empty cache. */
function mount() {
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  act(() =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <ImportAnswersButton assignmentId="a1" />
      </QueryClientProvider>
    )
  );
}
afterEach(() => {
  act(() => root.unmount());
  container.remove();
  document.body.innerHTML = '';
});

const button = (name: string) =>
  [...document.querySelectorAll('button')].find((item) =>
    item.textContent?.startsWith(name)
  ) as HTMLButtonElement;

async function readPasted() {
  await act(async () => button('Import answers…').click());
  const area = document.querySelector('textarea') as HTMLTextAreaElement;
  await act(async () => {
    const setter = Object.getOwnPropertyDescriptor(
      HTMLTextAreaElement.prototype,
      'value'
    )!.set!;
    setter.call(area, '1\tH2O');
    area.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await act(async () => button('Read pasted rows').click());
}

it('sends pasted rows as a spreadsheet and lists every question with before and after', async () => {
  await readPasted();
  expect(previewAnswerImport).toHaveBeenCalledWith(
    'a1',
    'pasted.tsv',
    '1\tH2O'
  );
  const text = document.body.textContent ?? '';
  expect(text).toContain('H2O | Water');
  expect(text).toContain('A → B');
  expect(text).toContain('Unchanged');
  expect(text).toContain('Not in the file');
  expect(text).toContain('The assignment has no such question.');
  expect(text).toContain(
    "Use the file's points: 6 points (assignment: 5 points)"
  );
  expect(button('Apply').textContent).toBe('Apply (2)');
  expect(applyAnswerImport).not.toHaveBeenCalled();
});

it('drops a row that is unticked and applies the rest', async () => {
  await readPasted();
  const keep = document.querySelector(
    '[aria-label="Keep the file\'s answer for question 2"]'
  ) as HTMLElement;
  await act(async () => keep.click());
  expect(button('Apply').textContent).toBe('Apply (1)');
  await act(async () => button('Apply').click());
  const [, , , choices] = vi.mocked(applyAnswerImport).mock.calls[0];
  expect(choices).toMatchObject({
    '/q1': { keep: true, usePoints: false },
    '/q2': { keep: false },
  });
});

it('shows why a file could not be read and saves nothing', async () => {
  vi.mocked(previewAnswerImport).mockRejectedValue(
    new Error('This PDF has no text to read: it looks like a scan.')
  );
  await readPasted();
  expect(document.body.textContent).toContain('looks like a scan');
  expect(applyAnswerImport).not.toHaveBeenCalled();
});

// Whether the assistant is fenced on the system the test pretends to be.
let fenced = true;
vi.mock('@/api/assistant', () => ({
  assistantQuery: () => ({
    queryKey: ['assistant'],
    queryFn: async () => ({ assistant_fenced: fenced }),
  }),
}));

vi.mock('@/api/answer-import', () => ({
  previewAnswerImport: vi.fn(),
  applyAnswerImport: vi.fn(async () => 2),
  makeHandwrittenKeyFolder: vi.fn(async () => ({
    name: 'cs1-quiz-ai-answer-key',
    path: '/w/cs1-quiz-ai-answer-key',
    has_key: true,
  })),
  previewKeyFolder: vi.fn(),
}));

async function choose(label: string, file: File) {
  const input = document.querySelector(
    `[aria-label="${label}"]`
  ) as HTMLInputElement;
  Object.defineProperty(input, 'files', { value: [file], configurable: true });
  await act(async () => {
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
}

const scan = new File(['%PDF'], 'mine.pdf', { type: 'application/pdf' });

it('has the assistant read a copy filled in by hand, then reviews it', async () => {
  vi.mocked(previewKeyFolder)
    .mockRejectedValueOnce(
      new Error('The assistant has not written the key there yet.')
    )
    .mockResolvedValue(review);
  await act(async () => button('Import answers…').click());
  await choose('Filled-in assignment', scan);
  await act(async () => button('Prepare a folder').click());
  expect(makeHandwrittenKeyFolder).toHaveBeenCalledWith('a1', scan, false);
  expect(document.body.textContent).toContain('/w/cs1-quiz-ai-answer-key');
  await act(async () => button('Check what the assistant').click());
  expect(document.body.textContent).toContain('not written the key there yet');
  await act(async () => button('Check what the assistant').click());
  expect(previewKeyFolder).toHaveBeenCalledWith('a1', 'cs1-quiz-ai-answer-key');
  expect(document.body.textContent).toContain('The assistant wrote this key.');
  expect(button('Apply').textContent).toBe('Apply (2)');
  expect(applyAnswerImport).not.toHaveBeenCalled();
});

it('offers the assistant for a scan chosen as a key file', async () => {
  vi.mocked(previewAnswerImport).mockRejectedValue(
    new ApiError(422, { detail: 'No text.', code: 'no_text_pdf' })
  );
  await act(async () => button('Import answers…').click());
  await choose('Answer file', scan);
  expect(button('Prepare a folder')).toBeTruthy();
  await act(async () => button('Choose another file').click());
  expect(button('Read pasted rows')).toBeTruthy();
});

it('has a button that opens the file window, and reads the chosen file', async () => {
  await act(async () => button('Import answers…').click());
  const input = document.querySelector(
    '[aria-label="Answer file"]'
  ) as HTMLInputElement;
  const opened = vi.spyOn(input, 'click').mockImplementation(() => {});
  await act(async () => button('Browse files…').click());
  expect(opened).toHaveBeenCalledOnce();
  const file = new File(['1: H2O'], 'key.txt');
  Object.defineProperty(input, 'files', { value: [file], configurable: true });
  await act(async () => {
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
  expect(previewAnswerImport).toHaveBeenCalledWith('a1', 'key.txt', file);
  expect(button('Apply').textContent).toBe('Apply (2)');
});

it('warns before the folder is made where the assistant is not fenced', async () => {
  fenced = false;
  vi.mocked(makeHandwrittenKeyFolder).mockClear();
  await act(async () => button('Import answers…').click());
  await choose('Filled-in assignment', scan);
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
  await act(async () => button('Prepare a folder').click());
  expect(makeHandwrittenKeyFolder).not.toHaveBeenCalled();
  expect(document.body.textContent).toContain('not fenced in');
  await act(async () => button('Prepare it anyway').click());
  expect(makeHandwrittenKeyFolder).toHaveBeenCalledWith('a1', scan, true);
  fenced = true;
});

async function openDialog() {
  await act(async () => button('Import answers…').click());
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

it('reads the answer key of a chosen folder into the same review', async () => {
  vi.mocked(browseFolder).mockResolvedValue('/t/Quiz 3');
  vi.mocked(previewFolderImport).mockResolvedValue(review);
  await openDialog();
  await act(async () => button('Choose folder…').click());
  expect(previewFolderImport).toHaveBeenCalledWith('a1', '/t/Quiz 3');
  expect(document.body.textContent).toContain('From the folder.');
  expect(applyAnswerImport).not.toHaveBeenCalled();
});

it('changes nothing when the folder window is closed', async () => {
  vi.mocked(browseFolder).mockResolvedValue(null);
  await openDialog();
  await act(async () => button('Choose folder…').click());
  expect(previewFolderImport).not.toHaveBeenCalled();
  expect(document.querySelector('textarea')).not.toBeNull();
});

it('offers no folder choice on another computer', async () => {
  // Asked when the button first shows, so show it again.
  server.folders = false;
  act(() => root.unmount());
  container.remove();
  mount();
  await openDialog();
  expect(button('Choose folder…')).toBeUndefined();
});
