/**
 * The editor of an answer key, as questions or as Markdown, and its saving.
 * One editor serves three pages, which show different halves of the same key
 * (`view`): Create assignment and Questions show what students get, with the
 * PDF beside it; Answers & rubric shows the answers and rubrics, with the
 * answer key as its preview. A new assignment also says whether its draft is
 * kept in the browser.
 */
import type React from 'react';
import { ErrorAlert } from '@/components/error-alert';
import {
  Activity,
  lazy,
  Suspense,
  startTransition,
  useCallback,
  useEffect,
  useId,
  useImperativeHandle,
  memo,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type Ref,
} from 'react';
import { Link } from '@tanstack/react-router';
import {
  ArrowLeft,
  ArrowRight,
  CircleHelp,
  Eye,
  LoaderCircle,
  Plus,
  Upload,
} from 'lucide-react';
import { PageHeading } from '@/components/page-heading';
import { PaneLoading } from '@/components/loading';
import { AssignmentPanes, sidePanelId } from '@/components/assignment-panes';
import { FormatGuidePanel } from '@/components/format-guide-panel';
import { AssignmentActions } from '@/components/assignment-actions';
import { AddStandardRubricsDialog } from '@/components/add-standard-rubrics';
import {
  DuplicateAssignmentDialog,
  useDuplicableAssignment,
} from '@/components/duplicate-assignment-dialog';
import { ImportAnswersButton } from '@/components/import-answers-dialog';
import { KeyPreviewDialog } from '@/components/key-preview-dialog';
import {
  PrintedPagesDialog,
  printableVersions,
} from '@/components/printed-pages-dialog';
import { PdfPreviewPanel } from '@/components/pdf-preview-panel';
import { KeySaveNotice } from '@/components/key-save-notice';
import { QAOutlinePopover, type OutlineProps } from '@/components/qa-outline';
import {
  ValidationStatus,
  validationMessageId,
} from '@/components/validation-status';
import { Button } from '@/components/ui/button';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Field } from '@/components/ui/field';
import type { MarkdownEditorNavigation } from '@/components/markdown-editor';
import type { VisualEditorNavigation } from '@/components/visual-assignment-editor';
import type { EditorView } from '@/components/visual-question-editor';
import {
  previewOutlineGroups,
  questionOutlineEntries,
  versionHeadingLineNumber,
  type OutlineEntry,
} from '@/lib/assignment-outline';
import { markdownLineHints } from '@/lib/markdown-hints';
import { withoutSourceLines } from '@/lib/validation-source-line';
import {
  useAssignmentDraft,
  type AssignmentDraftOptions,
} from '@/hooks/use-assignment-draft';
import { setPreference } from '@/stores/preferences';
import { keyRows } from '@/lib/answer-key-rows';
import { standardRubricFills } from '@/lib/standard-rubric';
import { useCoursePoints } from '@/hooks/use-course-points';
import { useMediaQuery } from '@/hooks/use-media-query';
import { DEFAULT_POINTS, starterKey } from '@/lib/standard-rubric';
import { Tabs, TabsList, TabsTrigger, TabsContent } from '@/components/ui/tabs';

const loadMarkdownEditor = () =>
  import('@/components/markdown-editor').then(({ MarkdownEditor }) => ({
    default: MarkdownEditor,
  }));
const loadVisualEditor = () =>
  import('@/components/visual-assignment-editor').then(
    ({ VisualAssignmentEditor }) => ({ default: VisualAssignmentEditor })
  );
const MarkdownEditor = lazy(loadMarkdownEditor);
const VisualAssignmentEditor = lazy(loadVisualEditor);

/** What the side panel shows: the PDF students get, or how Markdown
 * answer keys are written. */
type SidePanel = 'pdf' | 'guide';

type ActiveOutlineNavigation = {
  setActiveKey: (key: string | null) => void;
};

/** The Jump to button, told which question is in view without drawing the
 * whole editor again. */
const ActiveQuestions = memo(function ActiveQuestions({
  ref,
  footer,
  ...props
}: Omit<OutlineProps, 'activeKey'> & {
  ref?: Ref<ActiveOutlineNavigation>;
  footer?: ReactNode;
}) {
  const [activeKey, setActiveKey] = useState<string | null>(null);
  const updateActiveKey = useCallback((key: string | null) => {
    startTransition(() => {
      setActiveKey((current) => (current === key ? current : key));
    });
  }, []);
  useImperativeHandle(ref, () => ({ setActiveKey: updateActiveKey }), [
    updateActiveKey,
  ]);
  return <QAOutlinePopover {...props} activeKey={activeKey} footer={footer} />;
});

/** Whether a drag carries pictures to a question's picture area or into
 * the Markdown editor, rather than an answer key to import. */
function droppingPicture(event: React.DragEvent) {
  const target = event.target as Element | null;
  if (target?.closest?.('[data-picture-drop]')) return true;
  if (!target?.closest?.('.cm-editor')) return false;
  const items = Array.from(event.dataTransfer.items ?? []);
  return (
    items.length > 0 &&
    items.every(
      (item) => item.kind === 'file' && item.type.startsWith('image/')
    )
  );
}

/** What the page is called and what it says it is for. */
const HEADINGS: Record<EditorView, { title: string; description: string }> = {
  questions: {
    title: 'Questions',
    description:
      'Design what students get: the questions, pictures, answer types and pages.',
  },
  answers: {
    title: 'Answers & rubric',
    description:
      'Write each answer and its rubric, then save. Wording, choices and points are on Questions.',
  },
  full: {
    title: 'Answers & rubric',
    description: 'Write each answer, its points and its rubric, then save.',
  },
};

export function AssignmentEditor({
  view = 'questions',
  ...props
}: AssignmentDraftOptions & {
  /** Which half of the key to show. A new assignment starts with its
   * questions. */
  view?: EditorView;
}) {
  const { assignmentId, overview } = props;
  const questions = view === 'questions';
  // Its own for each editor: a page kept hidden has a form too, and a button
  // submits the first form with the name it asks for.
  const formId = useId();
  const coursePoints = useCoursePoints().points ?? DEFAULT_POINTS;
  const {
    source,
    originalSource,
    result,
    latestResult,
    checking,
    outline,
    visualBaseline,
    valid,
    dirty,
    markdownErrorLine,
    mode,
    openedModes,
    openMode,
    visualPending,
    markVisualPending,
    acceptVisualEdit,
    failVisualEdit,
    visualFailure,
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
    start,
    draftStatus,
    leaveQuestion,
    allowLeave,
  } = useAssignmentDraft(props);
  const editorRef = useRef<MarkdownEditorNavigation>(null);
  const [markdownNavigation, setMarkdownNavigation] = useState<{
    line: number;
  }>();
  const editorScrollRef = useRef<HTMLDivElement>(null);
  const [scrollReady, setScrollReady] = useState(false);
  const attachEditorScroll = useCallback((element: HTMLDivElement | null) => {
    editorScrollRef.current = element;
    setScrollReady(!!element);
  }, []);
  const visualEditorRef = useRef<VisualEditorNavigation>(null);
  const outlinePopoverRef = useRef<ActiveOutlineNavigation>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [visualOutline, setVisualOutline] = useState<OutlineEntry[]>([]);
  const [visualVersion, setVisualVersion] = useState('');
  // Questions start with their PDF in view where both fit side by side:
  // the same width at which `AssignmentPanes` puts them next to each other.
  const wide = useMediaQuery('(min-width: 65rem)');
  const [panel, setPanel] = useState<SidePanel | null>(
    questions && wide ? 'pdf' : null
  );
  const togglePanel = (next: SidePanel) =>
    setPanel((current) => (current === next ? null : next));
  const [previewOpen, setPreviewOpen] = useState(false);
  const [pagesOpen, setPagesOpen] = useState(false);
  const [rubricsOpen, setRubricsOpen] = useState(false);
  const [duplicateOpen, setDuplicateOpen] = useState(false);
  const [setupOpen, setSetupOpen] = useState(false);
  const [sheetName, setSheetName] = useState('');
  const duplicable = useDuplicableAssignment(assignmentId ?? '');
  const [dragging, setDragging] = useState(false);
  const [pictureError, setPictureError] = useState('');
  const canImport = !busy && !visualPending;
  const acceptOutline = useCallback(
    (entries: OutlineEntry[], version: string) => {
      startTransition(() => {
        setVisualOutline(entries);
        setVisualVersion(version);
      });
    },
    []
  );
  const updateActiveKey = useCallback((key: string | null) => {
    outlinePopoverRef.current?.setActiveKey(key);
  }, []);

  const [initialMode] = useState(mode);
  useEffect(() => {
    const preload =
      initialMode === 'markdown' ? loadVisualEditor : loadMarkdownEditor;
    const preloadInactiveEditor = () => {
      void preload().catch(() => undefined);
    };
    if ('requestIdleCallback' in window) {
      const idle = window.requestIdleCallback(preloadInactiveEditor, {
        timeout: 3000,
      });
      return () => window.cancelIdleCallback(idle);
    }
    const timer = globalThis.setTimeout(preloadInactiveEditor, 1000);
    return () => globalThis.clearTimeout(timer);
  }, [initialMode]);

  const outlineEntries = useMemo(
    () =>
      mode === 'visual'
        ? visualOutline
        : outline
          ? questionOutlineEntries(previewOutlineGroups(outline.document))
          : [],
    [mode, visualOutline, outline]
  );
  const lineHints = useMemo(
    () => (outline ? markdownLineHints(outline) : []),
    [outline]
  );
  const latestError = latestResult?.error;
  const editorHints = useMemo(
    () =>
      valid
        ? lineHints
        : latestError
          ? markdownErrorLine === null
            ? []
            : [
                {
                  line: markdownErrorLine,
                  text: latestError,
                  tone: 'error' as const,
                },
              ]
          : null,
    [valid, lineHints, latestError, markdownErrorLine]
  );
  const visibleOutlineEntries = useMemo(
    () =>
      mode === 'visual'
        ? outlineEntries.filter((entry) => entry.version === visualVersion)
        : outlineEntries,
    [mode, outlineEntries, visualVersion]
  );
  const errorLocation = latestError ? latestResult?.location : null;
  const errorEntry = useMemo(() => {
    if (mode !== 'visual' || !errorLocation?.question_path?.length)
      return undefined;
    const number = errorLocation.question_path
      .map((index) => index + 1)
      .join('.');
    return outlineEntries.find(
      (entry) =>
        entry.versionLabel.trim() === errorLocation.version &&
        entry.number === number
    );
  }, [mode, errorLocation, outlineEntries]);
  const errorPlace =
    mode === 'markdown'
      ? markdownErrorLine === null
        ? null
        : `Line ${markdownErrorLine}`
      : errorEntry
        ? `${errorEntry.versionLabel ? `Version ${errorEntry.versionLabel}, question` : 'Question'} ${errorEntry.number}${errorLocation?.rubric_path ? ', rubric' : ''}`
        : null;
  const shownError =
    latestError && mode === 'visual'
      ? withoutSourceLines(latestError)
      : latestError;
  const errorGoTo = visualFailure
    ? undefined
    : errorEntry
      ? { label: 'Show question', onSelect: goToError }
      : markdownErrorLine !== null && !visualPending
        ? {
            label:
              mode === 'visual'
                ? 'Show in Markdown'
                : `Go to line ${markdownErrorLine}`,
            onSelect: goToError,
          }
        : undefined;
  function goToError() {
    if (
      mode === 'visual' &&
      latestResult?.location &&
      visualEditorRef.current?.navigateError(latestResult.location)
    )
      return;
    if (markdownErrorLine !== null && !visualPending) {
      setMarkdownNavigation({ line: markdownErrorLine });
      openMode('markdown');
    }
  }
  const outlineProps = {
    entries: visibleOutlineEntries,
    errorKey: errorEntry?.key ?? null,
    outdated: mode === 'markdown' && !!latestError,
    disabled: busy,
    editorId: mode === 'visual' ? 'visual-editor' : 'qaMarkdown',
    showVersionHeadings: mode === 'markdown',
    onVersionSelect: (version: string) => {
      const firstQuestion = outlineEntries.find(
        (entry) => entry.version === version
      );
      if (latestError || !firstQuestion || firstQuestion.line == null) return;
      const heading = versionHeadingLineNumber(
        source,
        version,
        firstQuestion.line
      );
      if (heading === null) return;
      editorRef.current?.focusLine(heading);
      updateActiveKey(firstQuestion.key);
    },
    onSelect: (entry: OutlineEntry) => {
      if (busy) return;
      if (mode === 'visual') visualEditorRef.current?.navigate(entry);
      else if (!latestError && entry.line !== null)
        editorRef.current?.focusLine(entry.line);
      else return;
      updateActiveKey(entry.key);
    },
  };

  // Adding a question changes the structure the outline or the scans fix.
  const canAddQuestion =
    mode === 'visual' &&
    view !== 'answers' &&
    !!visualBaseline &&
    !overview?.structureLocked;
  const showQuestions = visibleOutlineEntries.length > 0 || canAddQuestion;
  // The saved questions, for "Add standard rubrics".
  const savedRows = overview?.fields
    ? keyRows(overview.qa, overview.fields)
    : [];
  const missingRubrics =
    standardRubricFills(savedRows, coursePoints.partial_fraction).length > 0;
  // Actions on the saved key wait for unsaved changes, which they would lose.
  const menuItems = overview
    ? [
        ...(missingRubrics && !questions
          ? [
              {
                label: 'Add standard rubrics…',
                disabled: dirty,
                onSelect: () => setRubricsOpen(true),
              },
            ]
          : []),
        ...(duplicable
          ? [
              {
                label: 'Duplicate as new assignment…',
                disabled: dirty,
                onSelect: () => setDuplicateOpen(true),
              },
            ]
          : []),
      ]
    : [];
  // On an uploaded PDF the answer boxes are the teacher's: they move with their
  // questions. GraderCraft makes the outline of its own PDF again on every save.
  const ownPdf = !!overview?.versionsWithOwnPdf?.length;
  // Not for a PDF the teacher uploaded: its students get that one instead.
  const printable = outline
    ? printableVersions(
        outline.document.versions ?? [],
        overview?.versionsWithOwnPdf ?? []
      )
    : null;
  const importLabel = overview ? 'Replace answer key' : 'Import answer key';

  return (
    <div
      // Not too wide, so lines stay short; the side panel needs the width.
      // `gc-colored-buttons` colors the buttons of the Questions view by what
      // they do (see `data-tone`).
      className={`relative flex min-h-0 w-full flex-1 flex-col ${panel ? '' : 'max-w-6xl'} ${questions ? 'gc-colored-buttons' : ''}`}
      onDragOver={(event) => {
        if (!canImport || !event.dataTransfer.types.includes('Files')) return;
        if (droppingPicture(event)) return setDragging(false);
        event.preventDefault();
        setDragging(true);
      }}
      onDragLeave={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null))
          setDragging(false);
      }}
      onDropCapture={(event) => {
        if (!event.dataTransfer.types.includes('Files')) return;
        // A picture dropped on a question (or into the Markdown) is added to it.
        if (droppingPicture(event)) return setDragging(false);
        event.preventDefault();
        event.stopPropagation();
        setDragging(false);
        if (canImport) void upload(event.dataTransfer.files[0]);
      }}
    >
      {!overview && (
        // The draft's own guard keeps the text, or asks, before leaving.
        <Button
          variant="ghost"
          size="sm"
          className="-ms-3 mb-1 self-start"
          disabled={saving}
          nativeButton={false}
          render={<Link to="/assignments/new" />}
        >
          <ArrowLeft aria-hidden="true" />
          Back
        </Button>
      )}
      {overview && view === 'answers' && (
        <Button
          variant="ghost"
          size="sm"
          className="-ms-3 mb-1 self-start"
          disabled={saving}
          nativeButton={false}
          render={
            <Link
              to="/assignments/$assignmentId/questions"
              params={{ assignmentId: overview.assignment.id }}
            />
          }
        >
          <ArrowLeft aria-hidden="true" />
          Back to Questions
        </Button>
      )}
      <PageHeading
        className="mb-4"
        title={overview ? HEADINGS[view].title : 'Create assignment'}
        description={
          overview
            ? HEADINGS[view].description
            : 'Build questions visually or write Markdown. You can also drop in an existing answer key.'
        }
        actions={
          <div className="flex flex-wrap items-center gap-2">
            {/* Not a live region: it would be read out while typing. */}
            {draftStatus === 'kept' && (
              <p className="text-xs text-muted-foreground">
                Draft kept on this computer
              </p>
            )}
            {!overview && (
              <Button
                type="button"
                variant="outline"
                data-tone="blue"
                disabled={!canImport}
                onClick={() => fileInputRef.current?.click()}
              >
                <Upload aria-hidden="true" />
                {reading ? 'Reading file…' : importLabel}
              </Button>
            )}
            {overview && !questions && (
              // A disabled fieldset disables the button inside it.
              <fieldset
                className="contents"
                disabled={dirty || busy}
                title={dirty ? 'Save your changes first' : undefined}
              >
                <ImportAnswersButton assignmentId={overview.assignment.id} />
              </fieldset>
            )}
            <Button
              type="submit"
              form={formId}
              // On Questions the next step is the main button.
              variant={questions ? 'outline' : 'default'}
              disabled={!valid || busy || (!!overview && !dirty)}
            >
              {saving && (
                <LoaderCircle
                  className="motion-safe:animate-spin"
                  aria-hidden="true"
                />
              )}
              {overview ? 'Save changes' : 'Create assignment'}
            </Button>
            {questions && (
              <Button
                type="button"
                disabled={!valid || busy}
                onClick={() => void openAnswers()}
              >
                Add answers & rubric
                <ArrowRight aria-hidden="true" />
              </Button>
            )}
            {overview && (
              <AssignmentActions
                assignment={overview.assignment}
                disabled={saving}
                unsaved={dirty}
                items={menuItems}
                onReplace={() => fileInputRef.current?.click()}
                onDeleted={allowLeave}
              />
            )}
          </div>
        }
      />
      {overview && (
        <>
          <KeySaveNotice
            assignmentId={overview.assignment.id}
            blocked={dirty}
          />
          <AddStandardRubricsDialog
            assignmentId={overview.assignment.id}
            rows={savedRows}
            open={rubricsOpen}
            onOpenChange={setRubricsOpen}
          />
          {duplicable && (
            <DuplicateAssignmentDialog
              assignment={duplicable}
              open={duplicateOpen}
              onOpenChange={setDuplicateOpen}
            />
          )}
        </>
      )}
      {overview && !questions && outline && (
        <KeyPreviewDialog
          open={previewOpen}
          onOpenChange={setPreviewOpen}
          preview={outline}
          current={valid}
          blocked={busy || visualPending}
        />
      )}
      {view === 'full' && overview && outline && printable && (
        <PrintedPagesDialog
          open={pagesOpen}
          onOpenChange={setPagesOpen}
          versions={printable}
          source={source}
          preview={outline}
          current={valid}
          blocked={busy || visualPending}
          savedAssignment={
            assignmentId
              ? { id: assignmentId, source: originalSource }
              : undefined
          }
          styleId={overview.styleId}
          onEditSource={busy ? undefined : (next) => edit(next)}
        />
      )}
      <input
        ref={fileInputRef}
        type="file"
        accept=".md,text/markdown,text/plain"
        disabled={!canImport}
        className="hidden"
        aria-label={importLabel}
        onChange={(event) => {
          void upload(event.target.files?.[0]);
          event.target.value = '';
        }}
      />
      <div className="space-y-3 empty:hidden">
        {!dirty &&
          overview?.check?.errors.map((message) => (
            <p key={message} role="alert" className="text-destructive">
              {message}
            </p>
          ))}
        {overview?.graded && (
          <p className="text-muted-foreground">
            This assignment has scans or submissions. Change wording, pictures,
            points, correct answers and rubrics freely: saved grades follow the
            new key. Questions cannot be added, removed or reordered, and answer
            space and page breaks stay as printed; to change those, duplicate
            the assignment.
          </p>
        )}
        {view !== 'answers' && !overview?.graded && ownPdf && (
          <p className="text-muted-foreground">
            Each question's answer box on the PDF moves with it when you add,
            remove or reorder questions here. A new question has no box until
            you draw one on the{' '}
            <Link
              to="/assignments/$assignmentId/outline"
              params={{ assignmentId: overview.assignment.id }}
              className="text-foreground underline underline-offset-4"
            >
              Outline
            </Link>
            .
          </p>
        )}
        {(saving || saveMessage || reading || uploadedFileName) && (
          <p role="status" className="text-muted-foreground">
            {saving
              ? 'Saving assignment. Keep this page open.'
              : reading
                ? 'Reading file…'
                : saveMessage ||
                  `Imported ${uploadedFileName}. Review it, then ${overview ? 'save your changes' : 'create the assignment'}.`}
          </p>
        )}
        {(draftStatus === 'unavailable' || draftStatus === 'conflict') && (
          <p role="alert" className="text-destructive">
            {draftStatus === 'conflict'
              ? 'Another window has a newer draft of a new assignment, so what you write here is not being kept. Create this assignment before you leave.'
              : 'This draft cannot be kept on this computer, because the browser’s storage is full or turned off. Create the assignment before you leave.'}
          </p>
        )}
        {uploadError && <ErrorAlert error={uploadError} />}
        {error && <ErrorAlert error={error} />}
        {saved && (
          <Link
            to="/assignments/$assignmentId"
            params={{ assignmentId: saved.id }}
            className="underline"
          >
            Open {saved.title}
          </Link>
        )}
      </div>
      <form
        id={formId}
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
        className="mt-4 flex min-h-0 flex-1 flex-col pb-4"
      >
        <AssignmentPanes
          open={panel !== null}
          onOpenChange={(open) => {
            // Only closing comes from the divider: it is off while closed.
            if (!open) setPanel(null);
          }}
          editor={
            <section
              className="@container flex h-full min-h-0 min-w-0 flex-col"
              aria-label="Assignment editor"
            >
              <Tabs
                className="min-h-0 flex-1"
                value={mode}
                onValueChange={(value) => {
                  if (value === 'visual' || value === 'markdown') {
                    openMode(value);
                    setPreference('editorMode', value);
                    // The format guide belongs to the Markdown view.
                    if (value === 'visual')
                      setPanel((current) =>
                        current === 'guide' ? null : current
                      );
                  }
                  updateActiveKey(null);
                }}
              >
                <div className="shrink-0">
                  <div className="flex flex-wrap items-center gap-2 border-b pb-2">
                    <TabsList aria-label="Editor mode" className="border-b-0">
                      <TabsTrigger value="visual">Visual</TabsTrigger>
                      <TabsTrigger value="markdown" disabled={visualPending}>
                        Markdown
                      </TabsTrigger>
                    </TabsList>
                    <ValidationStatus
                      checking={checking}
                      error={visualFailure || shownError}
                      place={visualFailure ? null : errorPlace}
                      preview={latestResult?.data}
                      goTo={errorGoTo}
                      onRetry={
                        visualFailure
                          ? () => visualEditorRef.current?.retry()
                          : mode === 'markdown'
                            ? retryValidation
                            : undefined
                      }
                    />
                    <div className="ms-auto flex flex-wrap items-center gap-1">
                      {showQuestions && (
                        <ActiveQuestions
                          ref={outlinePopoverRef}
                          {...outlineProps}
                          footer={
                            canAddQuestion && (
                              <Button
                                type="button"
                                variant="ghost"
                                data-tone="green"
                                className="w-full justify-start"
                                disabled={busy}
                                onClick={() =>
                                  visualEditorRef.current?.addQuestion()
                                }
                              >
                                <Plus aria-hidden="true" />
                                Add question
                              </Button>
                            )
                          }
                        />
                      )}
                      <Button
                        type="button"
                        variant="outline"
                        data-tone="violet"
                        disabled={!!overview && !outline}
                        aria-expanded={questions ? panel === 'pdf' : undefined}
                        aria-controls={questions ? sidePanelId : undefined}
                        onClick={() =>
                          questions ? togglePanel('pdf') : setPreviewOpen(true)
                        }
                      >
                        <Eye aria-hidden="true" />
                        Preview
                      </Button>
                    </div>
                  </div>
                </div>
                <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
                  <TabsContent
                    value="visual"
                    keepMounted
                    ref={attachEditorScroll}
                    className="flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-contain pe-4"
                  >
                    {openedModes.visual && scrollReady && (
                      <Suspense
                        fallback={
                          <PaneLoading label="Loading Visual editor…" />
                        }
                      >
                        <Activity
                          mode={mode === 'visual' ? 'visible' : 'hidden'}
                        >
                          {visualBaseline ? (
                            <VisualAssignmentEditor
                              key={visualBaseline.source}
                              ref={visualEditorRef}
                              onOutlineChange={acceptOutline}
                              onActiveChange={updateActiveKey}
                              source={visualBaseline.source}
                              preview={visualBaseline.preview}
                              view={view}
                              disabled={busy}
                              structureLocked={!!overview?.structureLocked}
                              ownPdf={ownPdf}
                              scrollElementRef={editorScrollRef}
                              onPending={markVisualPending}
                              onResult={acceptVisualEdit}
                              onFailure={failVisualEdit}
                              errorKey={errorEntry?.key}
                              validationError={shownError}
                              problems={overview?.check?.problems}
                              fields={overview?.fields}
                              setupOpen={setupOpen}
                              onSetupOpenChange={setSetupOpen}
                              sheetName={sheetName}
                              onSheetNameChange={setSheetName}
                              styleId={overview?.styleId}
                              onSeePages={
                                // Questions have their PDF in Preview.
                                view === 'full' && printable
                                  ? () => setPagesOpen(true)
                                  : undefined
                              }
                            />
                          ) : source.trim() ? (
                            <div className="space-y-3 py-4">
                              <p role="status">
                                {result?.error || 'Reading assignment…'}
                              </p>
                              <Button
                                type="button"
                                variant="outline"
                                onClick={() => openMode('markdown')}
                              >
                                Open Markdown
                              </Button>
                            </div>
                          ) : (
                            <div className="space-y-4 py-8">
                              <p>
                                Start with a blank question, or import an
                                existing Markdown answer key.
                              </p>
                              <Button
                                type="button"
                                onClick={() =>
                                  // One question with no text and the
                                  // standard rubric. A key
                                  // needs at least one question.
                                  start(
                                    starterKey(
                                      coursePoints.default_points,
                                      coursePoints.partial_fraction
                                    )
                                  )
                                }
                              >
                                Start assignment
                              </Button>
                            </div>
                          )}
                        </Activity>
                      </Suspense>
                    )}
                  </TabsContent>
                  <TabsContent
                    value="markdown"
                    keepMounted
                    className="flex min-h-0 flex-1 flex-col"
                  >
                    {openedModes.markdown && (
                      <Suspense
                        fallback={
                          <PaneLoading label="Loading Markdown editor…" />
                        }
                      >
                        <Field
                          data-invalid={!!latestError}
                          className="min-h-0 flex-1"
                        >
                          <div className="min-h-0 flex-1">
                            <MarkdownEditor
                              ref={editorRef}
                              id="qaMarkdown"
                              value={source}
                              disabled={busy}
                              onChange={edit}
                              invalid={!!latestError}
                              describedBy={
                                latestError ? validationMessageId : undefined
                              }
                              errorLine={markdownErrorLine}
                              navigation={markdownNavigation}
                              outlineEntries={outlineEntries}
                              lineHints={editorHints}
                              active={mode === 'markdown' && valid}
                              onActiveChange={updateActiveKey}
                              onPictureError={setPictureError}
                              className="h-full min-h-0"
                              placeholder={
                                '---\ntitle: Quiz 1\n---\n\n- (2 points) What is 1 + 1?\n  - **Correct**\n    - 2'
                              }
                            />
                          </div>
                          {pictureError && (
                            <p
                              role="alert"
                              className="text-sm text-destructive"
                            >
                              {pictureError}
                            </p>
                          )}
                          <div className="flex justify-end">
                            <Button
                              type="button"
                              variant="ghost"
                              size="xs"
                              aria-expanded={panel === 'guide'}
                              aria-controls={sidePanelId}
                              onClick={() => togglePanel('guide')}
                            >
                              <CircleHelp aria-hidden="true" />
                              Format guide
                            </Button>
                          </div>
                        </Field>
                      </Suspense>
                    )}
                  </TabsContent>
                  {dragging && (
                    <div
                      aria-hidden="true"
                      className="pointer-events-none absolute inset-0 z-30 flex items-center justify-center border-2 border-dashed border-ring bg-background/90 text-base font-medium"
                    >
                      Drop to {overview ? 'replace the' : 'import an'} answer
                      key
                    </div>
                  )}
                </div>
              </Tabs>
            </section>
          }
          panel={
            // Drawn only while open: a hidden PDF would still be made again
            // after each change.
            panel === 'guide' ? (
              <FormatGuidePanel onClose={() => setPanel(null)} />
            ) : panel === 'pdf' ? (
              <PdfPreviewPanel
                source={source}
                preview={outline}
                current={valid}
                blocked={busy || checking || visualPending}
                savedAssignment={
                  assignmentId
                    ? { id: assignmentId, source: originalSource }
                    : undefined
                }
                styleId={overview?.styleId}
                onEditSource={busy ? undefined : (next) => edit(next)}
                onClose={() => setPanel(null)}
              />
            ) : null
          }
        />
      </form>
      <AlertDialog
        open={!!leaveQuestion}
        onOpenChange={(open) => {
          if (!open) leaveQuestion?.answer(false);
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard unsaved changes?</AlertDialogTitle>
            <AlertDialogDescription>
              {leaveQuestion?.detail ??
                'What you have not saved is lost if you leave this page.'}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Stay here</AlertDialogCancel>
            <AlertDialogAction
              type="button"
              variant="warning"
              onClick={() => leaveQuestion?.answer(true)}
            >
              Discard
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
