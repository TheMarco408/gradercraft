/**
 * The state of the question editor: the answer key's text, its parsed
 * preview, saving, file import and the guard against losing changes. A new
 * assignment's text is also kept in the browser while it is written.
 */
import {
  startTransition,
  useCallback,
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react';
import { useBlocker, useRouter } from '@tanstack/react-router';
import {
  assignmentsQuery,
  createAssignment,
  previewAssignment,
  updateAssignment,
  type Assignment,
  type AnswerField,
  type KeyCheck,
  type QAPreview,
  type QuestionEdits,
  type VisualChange,
} from '@/api/queries';
import { ApiError } from '@/api/client';
import { schedulePreview } from '@/lib/debounced-preview';
import { usePreferences } from '@/stores/preferences';
import { errorMessage } from '@/lib/error-message';
import {
  validationSourceLine,
  type ValidationLocation,
} from '@/lib/validation-source-line';
import type { NewAssignmentDraftKeeper } from '@/lib/new-assignment-draft';

type PreviewResult = { source: string } & (
  | { data: QAPreview; error?: never; location?: never }
  | { error: string; location?: ValidationLocation | null; data?: never }
);

export type EditorMode = 'markdown' | 'visual';

/** The longest leaving waits, in milliseconds, for a change still being
 * checked by the server. */
const CHECK_WAIT = 5000;

const noSubscription = () => () => {};

/** The question the editor shows before changes are thrown away. */
export type LeaveQuestion = {
  detail?: string;
  answer: (leave: boolean) => void;
};

export type AssignmentDraftOptions =
  | {
      assignmentId?: never;
      initialSource?: never;
      overview?: never;
      /** Stores a new assignment's text so that leaving loses nothing. */
      keeper?: NewAssignmentDraftKeeper;
    }
  | {
      keeper?: never;
      assignmentId: string;
      initialSource: string;
      overview: {
        assignment: Assignment;
        qa: QAPreview;
        /** The assignment style it is printed with. */
        styleId?: string | null;
        /** The saved key's answer fields and what its check says. */
        fields?: AnswerField[];
        check?: KeyCheck;
        /** Questions cannot be added, removed or reordered (scans or
         * submissions). */
        structureLocked?: boolean;
        /** The versions printed from a PDF the teacher uploaded; '' for an
         * assignment without versions. Their answer boxes move with their
         * questions, and versions are then made on the Outline page. */
        versionsWithOwnPdf?: string[];
        /** Has scans or submissions: saves carry the grades along. */
        graded?: boolean;
      };
    };

export function useAssignmentDraft({
  assignmentId,
  initialSource = '',
  overview,
  keeper,
}: AssignmentDraftOptions) {
  const router = useRouter();
  const [originalSource, setOriginalSource] = useState(initialSource);
  // A continued draft differs from the empty original, so it is checked and
  // counts as unsaved work at once.
  const [source, setSource] = useState(keeper?.initialSource || initialSource);
  const [result, setResult] = useState<PreviewResult | undefined>(() =>
    overview ? { source: initialSource, data: overview.qa } : undefined
  );
  const [outline, setOutline] = useState<QAPreview | undefined>(overview?.qa);
  const [visualBaseline, setVisualBaseline] = useState<
    { source: string; preview: QAPreview } | undefined
  >(() =>
    overview ? { source: initialSource, preview: overview.qa } : undefined
  );
  const [retry, setRetry] = useState(0);
  const [mode, setMode] = useState<EditorMode>(
    () => usePreferences.getState().editorMode
  );
  const [openedModes, setOpenedModes] = useState(() => ({
    markdown: mode === 'markdown',
    visual: mode === 'visual',
  }));
  const [visualPending, setVisualPending] = useState(false);
  const [visualChecking, setVisualChecking] = useState(false);
  const [visualFailure, setVisualFailure] = useState('');
  const [uploadedFileName, setUploadedFileName] = useState('');
  const [reading, setReading] = useState(false);
  const [uploadError, setUploadError] = useState('');
  const fileRead = useRef(0);
  const [error, setError] = useState('');
  const [saveMessage, setSaveMessage] = useState('');
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState<Assignment>();
  const savingRef = useRef(false);
  const leaveAllowed = useRef(false);

  const current = result?.source === source;
  const valid = current && !!result.data && !!source.trim() && !visualPending;
  const latestResult = source.trim() ? result : undefined;
  const checking = visualChecking || (!!source.trim() && !current);
  const markdownErrorLine = visualFailure
    ? null
    : validationSourceLine(
        latestResult?.error,
        latestResult?.error ? latestResult.location : null
      );
  const dirty =
    !saved && (source !== originalSource || reading || visualPending);
  const busy = reading || saving || !!saved;

  // Follow external saves only when there is no local work to overwrite.
  // Keep the old base for a dirty draft so optimistic concurrency still
  // prevents replacing another editor's work without review.
  const [receivedSource, setReceivedSource] = useState(initialSource);
  if (
    overview &&
    initialSource !== receivedSource &&
    !reading &&
    !saving &&
    !visualPending &&
    source === originalSource
  ) {
    setReceivedSource(initialSource);
    setOriginalSource(initialSource);
    setSource(initialSource);
    setResult({ source: initialSource, data: overview.qa });
    setOutline(overview.qa);
    setVisualBaseline({ source: initialSource, preview: overview.qa });
  }

  const openMode = useCallback((nextMode: EditorMode) => {
    setOpenedModes((opened) =>
      opened[nextMode] ? opened : { ...opened, [nextMode]: true }
    );
    setMode(nextMode);
  }, []);
  const markVisualPending = useCallback(() => {
    setVisualPending(true);
    setVisualChecking(true);
  }, []);
  const failVisualEdit = useCallback((message: string) => {
    setVisualFailure(message);
    setVisualChecking(false);
  }, []);

  // The question editor's last draft and the edits that made it.
  const lastDraft = useRef<
    ({ base: string; qa_markdown: string } & QuestionEdits) | null
  >(null);

  /** The editor's edits, when they made exactly this key from the saved one. */
  function questionEditsFor(saving: string): QuestionEdits | undefined {
    const draft = lastDraft.current;
    if (!draft || draft.qa_markdown !== saving || draft.base !== originalSource)
      return undefined;
    return { edits: draft.edits, metadata: draft.metadata };
  }

  function edit(value: string) {
    setSource(value);
    setError('');
    setSaveMessage('');
  }

  const acceptVisualEdit = useCallback((change: VisualChange) => {
    setSaveMessage('');
    setSource(change.qa_markdown);
    lastDraft.current = change.made
      ? { ...change.made, qa_markdown: change.qa_markdown }
      : null;
    if (change.preview) setOutline(change.preview);
    if (change.validation_error) {
      setResult({
        source: change.qa_markdown,
        error: change.validation_error,
        location: change.validation_location,
      });
    } else if (change.preview) {
      setResult({ source: change.qa_markdown, data: change.preview });
    } else {
      setResult({
        source: change.qa_markdown,
        error: 'Check the rubric values.',
      });
    }
    setVisualPending(false);
    setVisualChecking(false);
    setVisualFailure('');
  }, []);

  function retryValidation() {
    setResult(undefined);
    setRetry((value) => value + 1);
  }

  const draftStatus = useSyncExternalStore(
    keeper?.subscribe ?? noSubscription,
    () => keeper?.status
  );
  // Declared before the effect that ends a wait below, so the keeper already
  // has the checked text when that wait ends.
  useEffect(() => keeper?.note(source), [keeper, source]);
  useEffect(() => {
    if (!keeper) return;
    // The page can go away without warning; store the last words at once.
    const keep = () => void keeper.flush();
    const keepWhenHidden = () => {
      if (document.visibilityState === 'hidden') keep();
    };
    window.addEventListener('pagehide', keep);
    document.addEventListener('visibilitychange', keepWhenHidden);
    return () => {
      window.removeEventListener('pagehide', keep);
      document.removeEventListener('visibilitychange', keepWhenHidden);
      keep();
    };
  }, [keeper]);

  // The question editor's changes reach `source` only after the server has
  // checked them. Leaving waits for that, so the draft has them.
  const checkingEdit = useRef(false);
  const uncheckedEdit = useRef(false);
  const checkDone = useRef<() => void>(undefined);
  useEffect(() => {
    checkingEdit.current = visualChecking;
    uncheckedEdit.current = visualPending;
    if (!visualChecking) checkDone.current?.();
  }, [visualChecking, visualPending, source]);

  function waitForCheck() {
    return new Promise<void>((resolve) => {
      if (!checkingEdit.current) return resolve();
      const timer = setTimeout(done, CHECK_WAIT);
      function done() {
        clearTimeout(timer);
        checkDone.current = undefined;
        resolve();
      }
      checkDone.current = done;
    });
  }

  // Asked on the page itself: in the desktop app `window.confirm` does not
  // wait for an answer, so leaving would go ahead without one.
  const [leaveQuestion, setLeaveQuestion] = useState<LeaveQuestion>();
  const openQuestion = useRef<LeaveQuestion['answer']>(undefined);
  function askToLeave(detail?: string) {
    // A second attempt to leave replaces the first, which stays put.
    openQuestion.current?.(false);
    return new Promise<boolean>((resolve) => {
      const answer = (leave: boolean) => {
        openQuestion.current = undefined;
        setLeaveQuestion(undefined);
        resolve(leave);
      };
      openQuestion.current = answer;
      setLeaveQuestion({ detail, answer });
    });
  }

  useBlocker({
    shouldBlockFn: async () => {
      if (leaveAllowed.current) return false;
      if (savingRef.current) return true;
      if (keeper) {
        await waitForCheck();
        if (uncheckedEdit.current)
          return !(await askToLeave(
            'Your last change could not be checked, so it is not in the draft.'
          ));
        return keeper.flush() ? false : !(await askToLeave());
      }
      if (!dirty) return false;
      if (!(await askToLeave())) return true;
      if (overview) {
        setSource(originalSource);
        setResult(undefined);
        setOutline(undefined);
        openMode('markdown');
        setVisualPending(false);
        setVisualChecking(false);
        setVisualFailure('');
        setUploadedFileName('');
        setError('');
        setUploadError('');
      }
      return false;
    },
    // Closing or reloading the window: the browser asks only if something
    // would be lost.
    enableBeforeUnload: () => {
      if (leaveAllowed.current) return false;
      if (savingRef.current) return true;
      if (!keeper) return dirty;
      return !keeper.flush() || visualPending;
    },
  });

  useEffect(() => {
    if (!source.trim() || current) return;
    return schedulePreview(
      (signal) => previewAssignment(source, signal),
      (response) => {
        if ('data' in response) {
          setOutline(response.data);
          startTransition(() => {
            setVisualBaseline({ source, preview: response.data });
          });
        } else if (outline) {
          startTransition(() => {
            setVisualBaseline({ source, preview: outline });
          });
        }
        setResult(
          'data' in response
            ? { source, data: response.data }
            : {
                source,
                error: errorMessage(response.error),
                location:
                  response.error instanceof ApiError
                    ? response.error.location
                    : null,
              }
        );
      },
      400
    );
  }, [source, retry, current, outline]);

  useEffect(
    () => () => {
      fileRead.current += 1;
    },
    []
  );

  async function upload(file: File | undefined) {
    if (!file) return;
    const id = ++fileRead.current;
    setReading(true);
    setUploadError('');
    try {
      const text = new TextDecoder('utf-8', { fatal: true }).decode(
        await file.arrayBuffer()
      );
      if (id === fileRead.current) {
        setResult(undefined);
        setOutline(undefined);
        setVisualBaseline(undefined);
        openMode('markdown');
        setSource(text);
        setUploadedFileName(file.name);
        setRetry((value) => value + 1);
      }
    } catch {
      if (id === fileRead.current)
        setUploadError(
          'Could not read this file. Choose a Markdown file or paste its content into the editor.'
        );
    } finally {
      if (id === fileRead.current) setReading(false);
    }
  }

  /** Open Answers & rubric, saving first if there is anything to save. When
   * saving fails the page stays, and `error` says why. */
  async function openAnswers() {
    if (assignmentId && !dirty) {
      await router.navigate({
        to: '/assignments/$assignmentId',
        params: { assignmentId },
      });
      return;
    }
    await save('answers');
  }

  /** Save the key. `next` is the page to open once it is saved; without it a
   * new assignment opens its Outline and a saved one stays where it is. */
  async function save(next?: 'answers') {
    if (
      !valid ||
      (overview && !dirty) ||
      reading ||
      savingRef.current ||
      leaveAllowed.current
    )
      return;
    savingRef.current = true;
    setSaving(true);
    setError('');
    setSaveMessage('');
    try {
      let assignment: Assignment;
      try {
        assignment = assignmentId
          ? await updateAssignment(assignmentId, source, originalSource, {
              questionEdits: questionEditsFor(source),
            })
          : await createAssignment(source);
      } catch (cause) {
        setError(errorMessage(cause));
        return;
      }
      leaveAllowed.current = true;
      // Created: there is no unfinished assignment to offer any more.
      keeper?.finish();
      if (overview) setOriginalSource(source);
      else setSaved(assignment);
      try {
        const queryClient = router.options.context.queryClient;
        await queryClient.cancelQueries({
          queryKey: assignmentsQuery.queryKey,
          exact: true,
        });
        queryClient.setQueryData(assignmentsQuery.queryKey, (previous) => [
          ...(previous ?? []).filter((item) => item.id !== assignment.id),
          assignment,
        ]);
        await queryClient.cancelQueries({
          queryKey: ['assignments', assignment.id],
        });
        // Everything read of the assignment is out of date: saving the key also
        // makes its outline and the pages per student of its scans again.
        queryClient.removeQueries({ queryKey: ['assignments', assignment.id] });
        void queryClient.invalidateQueries({
          queryKey: ['assignment-summaries'],
        });
        await queryClient.invalidateQueries({
          queryKey: assignmentsQuery.queryKey,
          exact: true,
        });
        if (next === 'answers') {
          await router.navigate({
            to: '/assignments/$assignmentId',
            params: { assignmentId: assignment.id },
          });
        } else if (overview) {
          await router.invalidate();
          setSaveMessage('Changes saved.');
        } else {
          await router.navigate({
            to: '/assignments/$assignmentId/outline',
            params: { assignmentId: assignment.id },
          });
        }
      } catch {
        setError(
          overview
            ? 'Assignment saved, but the overview could not refresh. Reload this page.'
            : 'Assignment saved, but its page could not open. Use the link below to try again.'
        );
      } finally {
        if (overview) leaveAllowed.current = false;
      }
    } finally {
      savingRef.current = false;
      setSaving(false);
    }
  }

  return {
    source,
    originalSource,
    result: current ? result : undefined,
    latestResult,
    checking,
    outline,
    visualBaseline,
    valid,
    dirty,
    markdownErrorLine,
    visualFailure,
    mode,
    openedModes,
    openMode,
    visualPending,
    markVisualPending,
    acceptVisualEdit,
    failVisualEdit,
    edit,
    retryValidation,
    reading,
    uploadError,
    uploadedFileName,
    upload,
    busy,
    saving,
    saved,
    saveMessage,
    error,
    save,
    openAnswers,
    /** Begin with the blank assignment `text`, which is not yet a draft. */
    start: (text: string) => {
      keeper?.start(text);
      edit(text);
    },
    draftStatus,
    leaveQuestion,
    allowLeave: () => {
      leaveAllowed.current = true;
    },
  };
}
