/**
 * The question editor: the Answers & rubric page of a saved assignment, and
 * the writing view of a new one. It edits the answer key as questions or as
 * Markdown, saves it, and offers a Preview of the result.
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
  useImperativeHandle,
  memo,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type Ref,
} from 'react';
import { Link } from '@tanstack/react-router';
import { CircleHelp, Eye, LoaderCircle, Plus, Upload } from 'lucide-react';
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
import { KeySaveNotice } from '@/components/key-save-notice';
import { QAOutlinePopover, type OutlineProps } from '@/components/qa-outline';
import {
  ValidationStatus,
  validationMessageId,
} from '@/components/validation-status';
import { Button } from '@/components/ui/button';
import { Field } from '@/components/ui/field';
import type { MarkdownEditorNavigation } from '@/components/markdown-editor';
import type { VisualEditorNavigation } from '@/components/visual-assignment-editor';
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

type ActiveOutlineNavigation = {
  setActiveKey: (key: string | null) => void;
};

/** The Questions button, told which question is in view without drawing the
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

export function AssignmentEditor(props: AssignmentDraftOptions) {
  const { assignmentId, overview } = props;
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
  const [panelOpen, setPanelOpen] = useState(false);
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
    mode === 'visual' && !!visualBaseline && !overview?.structureLocked;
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
        ...(missingRubrics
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
      // Not too wide, so lines stay short; the format guide needs the width.
      className={`relative flex min-h-0 w-full flex-1 flex-col ${panelOpen ? '' : 'max-w-6xl'}`}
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
      <PageHeading
        className="mb-4"
        title={overview ? 'Answers & rubric' : 'Create assignment'}
        description={
          overview
            ? 'Write each answer, its points and its rubric, then save.'
            : 'Build questions visually or write Markdown. You can also drop in an existing answer key.'
        }
        actions={
          <div className="flex flex-wrap items-center gap-2">
            {!overview && (
              <Button
                type="button"
                variant="outline"
                disabled={!canImport}
                onClick={() => fileInputRef.current?.click()}
              >
                <Upload aria-hidden="true" />
                {reading ? 'Reading file…' : importLabel}
              </Button>
            )}
            {overview && (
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
              form="assignment-form"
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
      {outline && (
        <KeyPreviewDialog
          open={previewOpen}
          onOpenChange={setPreviewOpen}
          preview={outline}
          current={valid}
          blocked={busy || visualPending}
        />
      )}
      {outline && printable && (
        <PrintedPagesDialog
          open={pagesOpen}
          onOpenChange={setPagesOpen}
          versions={printable}
          source={source}
          preview={outline}
          current={valid}
          blocked={busy || visualPending}
          savedAssignment={
            overview && assignmentId
              ? { id: assignmentId, source: originalSource }
              : undefined
          }
          styleId={overview?.styleId}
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
        {!overview?.graded && overview?.hasOutline && (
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
        id="assignment-form"
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
        className="mt-4 flex min-h-0 flex-1 flex-col pb-4"
      >
        <AssignmentPanes
          open={panelOpen}
          onOpenChange={setPanelOpen}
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
                    if (value === 'visual') setPanelOpen(false);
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
                        disabled={!outline}
                        onClick={() => setPreviewOpen(true)}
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
                              disabled={busy}
                              structureLocked={!!overview?.structureLocked}
                              hasOutline={!!overview?.hasOutline}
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
                              onSeePages={
                                printable ? () => setPagesOpen(true) : undefined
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
                                  edit(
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
                              aria-expanded={panelOpen}
                              aria-controls={sidePanelId}
                              onClick={() => setPanelOpen((open) => !open)}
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
            // Drawn only while open: its examples would otherwise sit hidden
            // in the page.
            panelOpen && (
              <FormatGuidePanel onClose={() => setPanelOpen(false)} />
            )
          }
        />
      </form>
    </div>
  );
}
