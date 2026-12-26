// @vitest-environment happy-dom
import { act, useLayoutEffect } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  useAssignmentDraft,
  type AssignmentDraftOptions,
} from './use-assignment-draft';
import { updateAssignment } from '@/api/queries';
import {
  KEEP_DELAY,
  NewAssignmentDraftKeeper,
  newAssignmentDraftKey,
  readNewAssignmentDraft,
} from '@/lib/new-assignment-draft';

const router = vi.hoisted(() => ({
  navigate: vi.fn(),
  options: {
    context: {
      queryClient: {
        cancelQueries: vi.fn(),
        setQueryData: vi.fn(),
        removeQueries: vi.fn(),
        invalidateQueries: vi.fn(),
      },
    },
  },
}));
vi.mock('@tanstack/react-router', () => ({
  useRouter: () => router,
  useBlocker: vi.fn(),
}));
vi.mock('@/api/queries', () => ({
  assignmentsQuery: { queryKey: ['assignments'] },
  createAssignment: vi.fn(),
  updateAssignment: vi.fn(),
  previewAssignment: vi.fn(),
}));
vi.mock('@/lib/debounced-preview', () => ({ schedulePreview: vi.fn() }));

let root: Root;
let container: HTMLDivElement;
let editor: ReturnType<typeof useAssignmentDraft>;
function Screen({ source }: { source: string }) {
  const draft = useAssignmentDraft({
    assignmentId: 'assignment',
    initialSource: source,
    overview: {
      assignment: { id: 'assignment' },
      qa: { document: { title: source } },
    },
  } as AssignmentDraftOptions);
  useLayoutEffect(() => {
    editor = draft;
  });
  return <div>{draft.source}</div>;
}
const render = (source: string) =>
  act(async () => root.render(<Screen source={source} />));

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it('adopts another tab’s save when the editable assignment has no local changes', async () => {
  await render('Original');
  await render('External save');
  expect(editor.source).toBe('External save');
  expect(editor.originalSource).toBe('External save');
  expect(editor.visualBaseline?.source).toBe('External save');
  expect(editor.dirty).toBe(false);
});

it('preserves local changes and their conflict baseline across an external save', async () => {
  await render('Original');
  await act(async () => editor.edit('Local draft'));
  await render('External save');
  expect(editor.source).toBe('Local draft');
  expect(editor.originalSource).toBe('Original');
  expect(editor.dirty).toBe(true);
});

it('does not overwrite a pending visual edit when an external save arrives', async () => {
  await render('Original');
  await act(async () => editor.markVisualPending());
  await render('External save');
  expect(editor.source).toBe('Original');
  expect(editor.visualPending).toBe(true);
});

// The question editor's edits travel with the save, so an
// assignment with an outline can add, remove or reorder questions.
const edits = [
  {
    source_line: 5,
    prompt: 'A',
    points: 1,
    answers: [],
    rubric: [],
    remove: true,
  },
];
async function saveDraft(base: string) {
  const { updateAssignment } = await import('@/api/queries');
  vi.mocked(updateAssignment).mockReset();
  vi.mocked(updateAssignment).mockResolvedValue({ id: 'assignment' } as never);
  await render('Original');
  await act(async () =>
    editor.acceptVisualEdit({
      qa_markdown: 'Without A',
      preview: { document: { title: 'T' } },
      validation_error: null,
      made: { base, edits, metadata: null },
    } as never)
  );
  await act(async () => editor.save());
  return vi.mocked(updateAssignment).mock.calls[0];
}

it('sends the editor’s edits when they made the key from the saved one', async () => {
  expect(await saveDraft('Original')).toEqual([
    'assignment',
    'Without A',
    'Original',
    { questionEdits: { edits, metadata: null } },
  ]);
});

it('sends no edits made from another key', async () => {
  expect(await saveDraft('Something else')).toEqual([
    'assignment',
    'Without A',
    'Original',
    { questionEdits: undefined },
  ]);
});

it('reads everything made from the key again after a save', async () => {
  const { queryClient } = router.options.context;
  queryClient.removeQueries.mockClear();
  queryClient.invalidateQueries.mockClear();
  await saveDraft('Original');
  // The outline and the pages per student of the scans are under this key.
  expect(queryClient.removeQueries).toHaveBeenCalledWith({
    queryKey: ['assignments', 'assignment'],
  });
  expect(queryClient.invalidateQueries).toHaveBeenCalledWith({
    queryKey: ['assignment-summaries'],
  });
});

// A new assignment's text is kept while it is written.
const key = newAssignmentDraftKey('teacher');
const kept = () => readNewAssignmentDraft(key)?.source;

function New({ keeper }: { keeper: NewAssignmentDraftKeeper }) {
  const draft = useAssignmentDraft({ keeper });
  useLayoutEffect(() => {
    editor = draft;
  });
  return null;
}

async function write(keeper = new NewAssignmentDraftKeeper(key)) {
  await act(async () => root.render(<New keeper={keeper} />));
  return keeper;
}
const type = (text: string) => act(async () => editor.edit(text));
const visualChange = (source: string) =>
  ({
    qa_markdown: source,
    preview: { document: { title: 'T' } },
    validation_error: null,
  }) as never;

/** What the router is given to decide whether leaving is allowed. */
async function blocker() {
  const { useBlocker } = await import('@tanstack/react-router');
  return vi.mocked(useBlocker).mock.lastCall![0] as unknown as {
    shouldBlockFn: () => Promise<boolean>;
    enableBeforeUnload: () => boolean;
  };
}

async function leave() {
  const { shouldBlockFn } = await blocker();
  let blocked: boolean | undefined;
  await act(async () => {
    void shouldBlockFn().then((value) => (blocked = value));
  });
  return () => blocked;
}

describe('a new assignment', () => {
  // Cleared before each test: unmounting after one stores its draft again.
  beforeEach(() => {
    localStorage.clear();
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('is kept shortly after typing, and leaves without a question', async () => {
    await write();
    await type('A question');
    expect(kept()).toBeUndefined();
    await act(async () => vi.advanceTimersByTime(KEEP_DELAY));
    expect(kept()).toBe('A question');
    expect(editor.draftStatus).toBe('kept');
    await type('A question, longer');
    expect((await leave())()).toBe(false);
    expect(kept()).toBe('A question, longer');
    expect(editor.leaveQuestion).toBeUndefined();
    expect((await blocker()).enableBeforeUnload()).toBe(false);
  });

  it.each([
    ['pagehide', () => window.dispatchEvent(new Event('pagehide'))],
    [
      'hiding the page',
      () => {
        vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
        document.dispatchEvent(new Event('visibilitychange'));
      },
    ],
    ['unmounting', () => root.unmount()],
  ])('is stored at once on %s', async (_name, event) => {
    await write();
    await type('Last words');
    await act(async () => void event());
    expect(kept()).toBe('Last words');
  });

  it('opens with a continued draft, unsaved and not rewritten', async () => {
    const first = new NewAssignmentDraftKeeper(key);
    first.note('Kept text');
    first.flush();
    const raw = localStorage.getItem(key);
    await write(new NewAssignmentDraftKeeper(key, readNewAssignmentDraft(key)));
    expect(editor.source).toBe('Kept text');
    expect(editor.dirty).toBe(true);
    await act(async () => vi.advanceTimersByTime(KEEP_DELAY));
    expect(localStorage.getItem(key)).toBe(raw);
  });

  it('does not count the untouched starter as a draft', async () => {
    await write();
    await act(async () => editor.start('Starter'));
    expect((await leave())()).toBe(false);
    expect(kept()).toBeUndefined();
  });

  it('waits for a change still being checked before it is left', async () => {
    await write();
    await type('Before');
    await act(async () => editor.markVisualPending());
    expect((await blocker()).enableBeforeUnload()).toBe(true);
    const blocked = await leave();
    expect(blocked()).toBeUndefined();
    await act(async () => editor.acceptVisualEdit(visualChange('After')));
    expect(blocked()).toBe(false);
    expect(kept()).toBe('After');
  });

  it('asks when the last change cannot be checked', async () => {
    await write();
    await type('Before');
    await act(async () => editor.markVisualPending());
    const blocked = await leave();
    await act(async () => editor.failVisualEdit('Server is gone'));
    expect(editor.leaveQuestion?.detail).toContain('could not be checked');
    await act(async () => editor.leaveQuestion!.answer(false));
    expect(blocked()).toBe(true);
    expect(editor.leaveQuestion).toBeUndefined();
  });

  it('asks before leaving when it cannot be kept', async () => {
    vi.stubGlobal('localStorage', {
      getItem: () => null,
      setItem: () => {
        throw new Error('full');
      },
    });
    await write();
    await type('A question');
    await act(async () => vi.advanceTimersByTime(KEEP_DELAY));
    expect(editor.draftStatus).toBe('unavailable');
    expect((await blocker()).enableBeforeUnload()).toBe(true);
    const stay = await leave();
    await act(async () => editor.leaveQuestion!.answer(false));
    expect(stay()).toBe(true);
    const go = await leave();
    await act(async () => editor.leaveQuestion!.answer(true));
    expect(go()).toBe(false);
  });

  it('removes the draft once created, and keeps it when creating fails', async () => {
    const { createAssignment } = await import('@/api/queries');
    vi.mocked(createAssignment).mockRejectedValueOnce(new Error('no'));
    await write();
    await act(async () => editor.acceptVisualEdit(visualChange('A question')));
    await act(async () => vi.advanceTimersByTime(KEEP_DELAY));
    await act(async () => editor.save());
    expect(kept()).toBe('A question');

    vi.mocked(createAssignment).mockResolvedValueOnce({ id: 'a1' } as never);
    await act(async () => editor.save());
    await act(async () => vi.runAllTimers());
    await act(async () => root.unmount());
    expect(localStorage.getItem(key)).toBeNull();
  });
});

it('asks on the page before discarding a saved assignment’s changes', async () => {
  await render('Original');
  await act(async () => editor.edit('Changed'));
  const stay = await leave();
  await act(async () => editor.leaveQuestion!.answer(false));
  expect(stay()).toBe(true);
  expect(editor.source).toBe('Changed');
  const go = await leave();
  await act(async () => editor.leaveQuestion!.answer(true));
  expect(go()).toBe(false);
  expect(editor.source).toBe('Original');
});

describe('opening Answers & rubric', () => {
  const answers = {
    to: '/assignments/$assignmentId',
    params: { assignmentId: 'assignment' },
  };
  beforeEach(() => {
    router.navigate.mockReset();
    vi.mocked(updateAssignment).mockReset();
  });
  /** The saved assignment with a changed question that has been checked. */
  async function changed() {
    await render('Saved');
    await act(async () =>
      editor.acceptVisualEdit({
        qa_markdown: 'Changed',
        preview: { document: { title: 'Changed' } },
      } as never)
    );
  }

  it('just goes there when there is nothing to save', async () => {
    await render('Saved');
    await act(async () => editor.openAnswers());
    expect(updateAssignment).not.toHaveBeenCalled();
    expect(router.navigate).toHaveBeenCalledWith(answers);
  });

  it('saves first, against the key it started from', async () => {
    vi.mocked(updateAssignment).mockResolvedValue({
      id: 'assignment',
    } as never);
    await changed();
    await act(async () => editor.openAnswers());
    expect(vi.mocked(updateAssignment).mock.lastCall?.slice(0, 3)).toEqual([
      'assignment',
      'Changed',
      'Saved',
    ]);
    expect(router.navigate).toHaveBeenCalledWith(answers);
  });

  it('stays and says why when saving fails', async () => {
    vi.mocked(updateAssignment).mockRejectedValue(
      new Error('Changed elsewhere')
    );
    await changed();
    await act(async () => editor.openAnswers());
    expect(router.navigate).not.toHaveBeenCalled();
    expect(editor.error).toContain('Changed elsewhere');
    expect(editor.source).toBe('Changed');
  });
});
