// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import AssistantPage from './assistant-page';
import type { ReactNode } from 'react';
import {
  acceptFix,
  deleteAllCopies,
  deleteCopy,
  makeCopy,
  makeKeyFolder,
  mergeCopy,
} from '@/api/assistant';
import { UNFENCED_WARNING } from '@/components/unfenced-confirm';

const baseCopy = {
  name: 'ai-assistant-1',
  path: '/course-ai-assistant/ai-assistant-1',
  purpose: 'grading',
  students: 1,
  ungraded: 1,
  graded_by_agent: 0,
  open_suggestions: 1,
  size_bytes: 3 * 1024 * 1024,
  finished: false,
  mcp_setup: 'mcp',
};
const overview = {
  title: 'Quiz 1',
  submission_count: 1,
  unanswered: 0,
  rubric_gaps: 0,
  can_grade: true,
  can_draft_rubrics: false,
  key_file: '/course/quiz1/qa.md',
  output_dir: '/course-ai-assistant',
  copies: [{ ...baseCopy }],
  copies_size_bytes: 3 * 1024 * 1024,
  key_folders: [],
  prompts: { grading: 'Grade.', rubrics: 'Rubrics.', key: 'Key.' },
  assistant_fenced: true,
};
const suggestion = {
  id: 's1',
  kind: 'answer',
  question: 'q1',
  version: '',
  message: 'Also right',
  fix: 'accept: loops',
  fixable: true,
  decision: '',
};

vi.mock('@/router', () => ({
  assistantRoute: {
    useLoaderData: () => ({
      assignment: { id: 'a1', title: 'Quiz 1' },
      overview,
    }),
  },
}));
vi.mock('@/api/assistant', () => ({
  assistantQuery: () => ({
    queryKey: ['assistant'],
    queryFn: async () => overview,
  }),
  leftoversQuery: () => ({
    queryKey: ['leftovers'],
    queryFn: async () => ({ all_graded: false, copies: 1, size_bytes: 0 }),
  }),
  suggestionsQuery: () => ({
    queryKey: ['suggestions'],
    queryFn: async () => [suggestion],
  }),
  mergePreviewQuery: () => ({
    queryKey: ['merge'],
    queryFn: async () => ({
      lines: ['2 grades and 1 reading to merge.'],
      grades: 0,
      requests: 0,
      readings: 1,
    }),
  }),
  acceptFix: vi.fn(async () => ({
    lines: ['q1 now accepts loops.'],
    grades: 0,
    requests: 0,
  })),
  dismissFix: vi.fn(),
  makeCopy: vi.fn(),
  mergeCopy: vi.fn(),
  deleteCopy: vi.fn(),
  deleteAllCopies: vi.fn(),
  makeKeyFolder: vi.fn(),
  storeKeyFolder: vi.fn(),
}));

vi.mock('@/components/ui/alert-dialog', () => {
  const Box = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  return {
    AlertDialog: ({
      open,
      children,
    }: {
      open: boolean;
      children: ReactNode;
    }) => (open ? <div role="dialog">{children}</div> : null),
    AlertDialogContent: Box,
    AlertDialogHeader: Box,
    AlertDialogTitle: Box,
    AlertDialogDescription: Box,
    AlertDialogFooter: Box,
    AlertDialogCancel: Box,
    AlertDialogAction: ({
      children,
      onClick,
    }: {
      children: ReactNode;
      onClick: (event: { preventDefault: () => void }) => void;
    }) => (
      <button data-action onClick={() => onClick({ preventDefault: () => {} })}>
        {children}
      </button>
    ),
  };
});

let root: Root;
let container: HTMLDivElement;
async function show(copies: object[] = [{ ...baseCopy }]) {
  Object.assign(overview, {
    copies,
    copies_size_bytes: copies.length * baseCopy.size_bytes,
  });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  client.setQueryData(['suggestions'], [suggestion]);
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <AssistantPage />
      </QueryClientProvider>
    )
  );
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(makeCopy).mockReset();
  vi.mocked(makeKeyFolder).mockReset();
  overview.assistant_fenced = true;
  vi.mocked(mergeCopy).mockReset();
  vi.mocked(deleteCopy).mockReset();
  vi.mocked(deleteAllCopies).mockReset();
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

function button(label: string) {
  const found = [...container.querySelectorAll('button')].find((item) =>
    item.textContent?.trim().startsWith(label)
  );
  if (!found) throw new Error(`no ${label} button`);
  return found;
}

it('asks whether qa.md follows before a fix is accepted, and sends the answer', async () => {
  await show();
  expect(container.textContent).toContain('Also right');
  expect(button('Accept').disabled).toBe(true);

  const workspaceOnly = [...container.querySelectorAll('label')].find((label) =>
    label.textContent?.includes('Workspace only')
  );
  await act(async () => workspaceOnly?.querySelector('input')?.click());
  expect(button('Accept').disabled).toBe(false);
  await act(async () => button('Accept').click());

  expect(acceptFix).toHaveBeenCalledWith('a1', 'ai-assistant-1', 's1', 'leave');
  expect(container.textContent).toContain('q1 now accepts loops.');
});

it('prepares one copy for reading and grading, and shows its size', async () => {
  await show([]);
  expect(container.textContent).not.toContain('Delete all copies');
  await act(async () => button('Prepare for your assistant').click());
  expect(makeCopy).toHaveBeenCalledWith('a1', 'grading', false);
  // Where the assistant is fenced, nothing is asked first.
  expect(container.textContent).not.toContain(UNFENCED_WARNING);
});

it('warns where the assistant is not fenced, and prepares only once confirmed', async () => {
  overview.assistant_fenced = false;
  await show([]);
  await act(async () => button('Prepare for your assistant').click());
  expect(makeCopy).not.toHaveBeenCalled();
  expect(container.querySelector('[role="dialog"]')?.textContent).toContain(
    UNFENCED_WARNING
  );
  await act(async () => button('Prepare it anyway').click());
  expect(makeCopy).toHaveBeenCalledWith('a1', 'grading', true);
  expect(container.querySelector('[role="dialog"]')).toBeNull();

  // The answer key's folder asks the same.
  await act(async () => button('Give the key to my assistant').click());
  expect(makeKeyFolder).not.toHaveBeenCalled();
  await act(async () => button('Prepare it anyway').click());
  expect(makeKeyFolder).toHaveBeenCalledWith('a1', true);
});

it('shows each copy with its size, folder and prompt', async () => {
  await show();
  expect(container.textContent).toContain('3.0 MB');
  expect(container.textContent).toContain(
    '/course-ai-assistant/ai-assistant-1'
  );
  expect(container.textContent).toContain('Grade.');
});

it('merges once the copy has results and keeps what it said after the copy is gone', async () => {
  vi.mocked(mergeCopy).mockResolvedValue({
    lines: [
      '2 grades saved.',
      'The assistant’s copy was deleted (freed 3.0 MB).',
    ],
    grades: 2,
    requests: 0,
    readings: 1,
    copy_deleted: true,
    freed_bytes: 3 * 1024 * 1024,
  });
  await show([{ ...baseCopy, graded_by_agent: 2 }]);
  expect(button('Merge results').disabled).toBe(false);
  await act(async () => button('Merge results').click());
  await act(async () => {});
  expect(mergeCopy).toHaveBeenCalledWith('a1', 'ai-assistant-1');
  expect(container.textContent).toContain('2 grades saved.');
  expect(container.textContent).toContain('copy was deleted (freed 3.0 MB)');
});

it('merges a copy that only has readings, using the preview', async () => {
  await show();
  expect(button('Merge results').disabled).toBe(false);
  expect(container.textContent).toContain('2 grades and 1 reading to merge.');
});

it('deletes one copy after a second press', async () => {
  await show();
  await act(async () => button('Delete copy').click());
  expect(deleteCopy).not.toHaveBeenCalled();
  await act(async () => button('Really delete the copy?').click());
  expect(deleteCopy).toHaveBeenCalledWith('a1', 'ai-assistant-1');
});

it('deletes all copies only after saying how many and that unmerged results are lost', async () => {
  vi.mocked(deleteAllCopies).mockResolvedValue({
    deleted: 2,
    freed_bytes: 6 * 1024 * 1024,
    lines: ['Deleted 2 copy(ies) of the assistant’s work (freed 6.0 MB).'],
  });
  await show([
    { ...baseCopy },
    { ...baseCopy, name: 'ai-assistant-2', path: '/x/ai-assistant-2' },
  ]);
  await act(async () => button('Delete all copies (6.0 MB)').click());
  expect(deleteAllCopies).not.toHaveBeenCalled();
  const dialog = container.querySelector('[role=dialog]')!;
  expect(dialog.textContent).toContain('2 copies');
  expect(dialog.textContent).toContain('not merged yet are lost');
  await act(async () =>
    dialog.querySelector<HTMLButtonElement>('[data-action]')!.click()
  );
  await act(async () => {});
  expect(deleteAllCopies).toHaveBeenCalledWith('a1');
  expect(container.textContent).toContain('freed 6.0 MB');
});
