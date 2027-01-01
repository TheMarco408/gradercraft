/**
 * The visual question editor: the title, instructions, page setup, versions
 * and every question of an answer key. It keeps its changes as edits against
 * the key it opened and sends them to the server, which answers with the new
 * Markdown. `AssignmentEditor` saves that text.
 */
import {
  memo,
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type Ref,
  type RefObject,
} from 'react';
import {
  partLetter,
  questionNumber,
  questionOutlineEntries,
  questionOutlineKey,
  type OutlineEntry,
} from '@/lib/assignment-outline';
import {
  editAssignmentDraft,
  type QAPreview,
  type DocumentEdit,
  type QuestionEdit,
  type VisualChange,
  type KeyCheck,
  type AnswerField,
} from '@/api/queries';
import { questionDraft } from '@/lib/question-draft';
import { useCoursePoints } from '@/hooks/use-course-points';
import {
  balancedEdits,
  undoBalance,
  type PointsSnapshot,
} from '@/lib/points-balance';
import { DEFAULT_POINTS, standardRubric } from '@/lib/standard-rubric';
import { useOutlineTracking } from '@/hooks/use-outline-tracking';
import { schedulePreview } from '@/lib/debounced-preview';
import { errorMessage } from '@/lib/error-message';
import {
  validationQuestionTarget,
  type ValidationLocation,
} from '@/lib/validation-source-line';
import { VersionBar } from './version-editor';
import {
  SortableQuestionList,
  type QuestionListNavigation,
} from './sortable-question-list';
import {
  VisualQuestionEditor,
  type EditorView,
} from './visual-question-editor';
import { PointsTotalBar } from './points-total-bar';
import { PageSetup, type PageSetupValues } from './page-setup';
import { InstructionsPicture } from './setup-picture';
import { Plus } from 'lucide-react';
import { Button } from './ui/button';
import { Input } from './ui/input';
import { Label } from './ui/label';
import { Textarea } from './ui/textarea';

type Question = QAPreview['document']['questions'][number];
type Part = NonNullable<Question['subquestions']>[number];

/** A part for the editor's list, made from its edit. */
function partFromEdit(edit: QuestionEdit): Part {
  return {
    id: `new-${-edit.source_line}`,
    source_line: edit.source_line,
    prompt: edit.prompt,
    points: edit.points,
    answers: edit.answers,
    choices: edit.choices ?? [],
    correct_choice_labels: edit.correct_choice_labels ?? [],
    select_all: edit.select_all ?? false,
    rubric: edit.rubric,
    answer_images: edit.answer_images ?? [],
    answer_code: edit.answer_code ?? null,
    space: edit.space === 'auto' ? null : edit.space,
    outcomes: [],
    new_page: false,
  };
}

const sumPoints = (points: number[]) =>
  points.reduce((total, value) => total + value, 0);

/** The page-setup fields as the saved key has them; an empty text or `src`
 * stands for "none". */
function pageSetup(document: QAPreview['document']): PageSetupValues {
  return {
    date: document.date ?? '',
    time_limit: document.time_limit ?? '',
    show_date: document.show_date ?? true,
    show_time_limit: document.show_time_limit ?? true,
    // A key leaves out the usual place, under the title.
    name_position: document.name_position ?? 'center',
    cover_page: document.cover_page ?? false,
    heading: document.heading ?? '',
    subtitle: document.subtitle ?? '',
    // A key leaves out the usual numbering, a bare "3".
    page_numbers: document.page_numbers ?? 'number',
    footer: document.footer ?? '',
    heading_image: document.heading_image ?? {
      src: '',
      alt: '',
      width: 60,
      draw: false,
    },
    instructions_image: document.instructions_image ?? {
      src: '',
      alt: '',
      width: 60,
      place: 'below',
    },
    blank_pages: document.blank_pages ?? 0,
    formula_sheet: document.formula_sheet ?? '',
  };
}

type Metadata = PageSetupValues &
  Pick<DocumentEdit, 'title' | 'instructions'> & {
    versions: NonNullable<DocumentEdit['versions']>;
    question_orders: NonNullable<DocumentEdit['question_orders']>;
  };

/** The fields the server reads as "leave as it is" when they are left out. */
const keptWhenUnchanged = [
  'show_date',
  'show_time_limit',
  'name_position',
  'cover_page',
  'heading',
  'subtitle',
  'page_numbers',
  'footer',
  'heading_image',
  'instructions_image',
  'blank_pages',
  'formula_sheet',
] as const;

/** The edit to send: page-setup fields only when they differ from the key. */
function documentEdit(metadata: Metadata, initial: Metadata): DocumentEdit {
  const edit: DocumentEdit = { ...metadata };
  for (const field of keptWhenUnchanged)
    if (JSON.stringify(metadata[field]) === JSON.stringify(initial[field]))
      delete edit[field];
  return edit;
}

const questionTargetId = (entry: OutlineEntry) =>
  `visual-question-${entry.line}`;

export type VisualEditorNavigation = {
  navigate: (entry: OutlineEntry) => void;
  navigateError: (location: ValidationLocation) => boolean;
  addQuestion: () => void;
  retry: () => void;
};

export const VisualAssignmentEditor = memo(function VisualAssignmentEditor({
  ref,
  onOutlineChange,
  onActiveChange,
  source,
  preview,
  view = 'full',
  disabled,
  structureLocked: lockedByGrades,
  ownPdf = false,
  scrollElementRef,
  onPending,
  onResult,
  onFailure,
  errorKey,
  validationError,
  problems,
  fields,
  setupOpen = false,
  onSetupOpenChange = () => {},
  sheetName = '',
  onSeePages,
  onSheetNameChange = () => {},
  styleId,
}: {
  ref?: Ref<VisualEditorNavigation>;
  onOutlineChange: (entries: OutlineEntry[], version: string) => void;
  onActiveChange: (key: string) => void;
  source: string;
  preview: QAPreview;
  /** Which half of the key to show; see `EditorView`. */
  view?: EditorView;
  disabled: boolean;
  structureLocked: boolean;
  /** Printed from the teacher's own PDF: its answer boxes move with their
   * questions on save, and versions are made on the Outline page. */
  ownPdf?: boolean;
  scrollElementRef?: RefObject<HTMLElement | null>;
  onPending: () => void;
  onResult: (result: VisualChange) => void;
  onFailure: (message: string) => void;
  errorKey?: string;
  validationError?: string;
  /** What the key check says about the saved questions. */
  problems?: KeyCheck['problems'];
  /** The saved key's answer fields: they list the options of a question whose
   * choices are still written in its text. */
  fields?: AnswerField[];
  /** Page setup, and the chosen formula sheet's name, are kept by the page so
   * they survive this editor being opened again after a save. */
  setupOpen?: boolean;
  onSetupOpenChange?: (open: boolean) => void;
  sheetName?: string;
  /** Opens the printed pages, when GraderCraft makes them. */
  onSeePages?: () => void;
  onSheetNameChange?: (name: string) => void;
  /** The style the assignment prints in, if it has one. */
  styleId?: string | null;
}) {
  // Questions are added, removed and moved where they are written.
  const structureLocked = lockedByGrades || view === 'answers';
  // All patches share this baseline until the user switches representation.
  const [baseline] = useState(() => ({ source, preview }));
  const [edits, setEdits] = useState<Record<number, QuestionEdit>>({});
  const [added, setAdded] = useState<Record<string, Question[]>>({});
  // Parts added in this editor, by the line of their question.
  const [addedParts, setAddedParts] = useState<Record<number, Part[]>>({});
  const nextQuestion = useRef(-1);
  const [initialMetadata] = useState<Metadata>(() => ({
    title: preview.document.title ?? '',
    instructions: preview.document.instructions ?? '',
    ...pageSetup(preview.document),
    question_orders: [],
    versions: (preview.document.versions?.length
      ? preview.document.versions
      : ['']
    ).map((label) => ({
      key: label,
      original_label: label as string | null,
      label,
    })),
  }));
  const [metadata, setMetadata] = useState(initialMetadata);
  const [retry, setRetry] = useState(0);
  // The last delete or split, for Undo: the message
  // and the edits that put things back.
  const [undo, setUndo] = useState<{
    message: string;
    restore: QuestionEdit[];
  } | null>(null);
  const revision = useRef(0);
  const versions = metadata.versions;
  const [version, setVersion] = useState(versions[0].key);
  const [draggingParent, setDraggingParent] = useState<number | null>();
  const questionListRef = useRef<QuestionListNavigation>(null);
  const editorRef = useRef<HTMLDivElement>(null);
  const editorHeaderRef = useRef<HTMLDivElement>(null);
  const versionBarRef = useRef<HTMLDivElement>(null);
  const compact = draggingParent !== undefined;
  // One question is open at a time; the others show only their heading.
  // Unset for a version means its first question is open.
  const [open, setOpen] = useState<{ version: string; line: number | null }>();
  const savedPoints = useCoursePoints().points;
  const coursePoints = savedPoints ?? DEFAULT_POINTS;
  const usualTotal = savedPoints?.target_total;
  // What the last balance changed, so one click undoes it.
  const [lastBalance, setLastBalance] = useState<{
    version: string;
    before: PointsSnapshot;
  } | null>(null);

  useEffect(() => {
    if (revision.current === 0) return;
    const currentRevision = revision.current;
    const sent = documentEdit(metadata, initialMetadata);
    return schedulePreview(
      (signal) =>
        editAssignmentDraft(
          baseline.source,
          Object.values(edits),
          sent,
          signal
        ),
      (result) => {
        if (revision.current !== currentRevision) return;
        if ('data' in result)
          // With the edits that made it: saving sends them, so boxes follow
          // their questions on an assignment with an outline.
          onResult({
            ...result.data,
            made: {
              base: baseline.source,
              edits: Object.values(edits),
              metadata: sent,
            },
          });
        else onFailure(errorMessage(result.error));
      }
    );
  }, [
    baseline.source,
    edits,
    metadata,
    initialMetadata,
    retry,
    onResult,
    onFailure,
  ]);

  /** A change to the title, instructions or page setup. */
  function changeMetadata(patch: (latest: Metadata) => Partial<Metadata>) {
    revision.current += 1;
    onPending();
    setMetadata((latest) => ({ ...latest, ...patch(latest) }));
  }

  function change(edit: QuestionEdit) {
    changeMany([edit]);
  }

  function changeMany(changed: QuestionEdit[]) {
    if (!changed.length) return;
    revision.current += 1;
    onPending();
    setEdits((previous) => ({
      ...previous,
      ...Object.fromEntries(changed.map((edit) => [edit.source_line, edit])),
    }));
  }

  function addQuestion() {
    const line = nextQuestion.current--;
    const question: Question = {
      id: `new-${-line}`,
      source_line: line,
      // Empty, so the field shows its grey placeholder.
      prompt: '',
      points: coursePoints.default_points,
      answers: [],
      rubric: standardRubric(
        coursePoints.default_points,
        coursePoints.partial_fraction
      ),
      correct_choice_labels: [],
      outcomes: [],
      new_page: false,
    };
    setAdded((previous) => ({
      ...previous,
      [version]: [...(previous[version] ?? []), question],
    }));
    change(questionDraft(question, version));
    setOpen({ version, line });
    setNavigation({ version, line });
  }

  /** A new, empty part with the course's usual points and rubric. */
  function blankPart(parent: number, version: string): QuestionEdit {
    const line = nextQuestion.current--;
    return {
      ...questionDraft(
        {
          id: `new-${-line}`,
          source_line: line,
          prompt: '',
          points: coursePoints.default_points,
          answers: [],
          rubric: standardRubric(
            coursePoints.default_points,
            coursePoints.partial_fraction
          ),
          correct_choice_labels: [],
          outcomes: [],
          new_page: false,
        },
        version
      ),
      parent_source_line: parent,
    };
  }

  function showParts(
    parent: QuestionEdit,
    parts: QuestionEdit[],
    version: string,
    focus: number
  ) {
    setAddedParts((previous) => ({
      ...previous,
      [parent.source_line]: [
        ...(previous[parent.source_line] ?? []),
        ...parts.map(partFromEdit),
      ],
    }));
    changeMany([parent, ...parts]);
    setOpen({ version, line: parent.source_line });
    setNavigation({ version, line: focus });
  }

  /** Add parts: the question's answer, rubric, points and space move to part
   * a, and an empty part b follows. Its text stays above. */
  function splitIntoParts(question: Question, version: string, number: string) {
    const before =
      edits[question.source_line!] ?? questionDraft(question, version);
    const first: QuestionEdit = {
      ...before,
      source_line: nextQuestion.current--,
      prompt: '',
      images: [],
      code: null,
      new_page: false,
      // A part takes its space in lines, never the rest of the page.
      space: before.space === 'rest' ? 'auto' : before.space,
      parent_source_line: question.source_line!,
      from_parent: true,
    };
    const second = blankPart(question.source_line!, version);
    const parent: QuestionEdit = {
      ...before,
      points: first.points + second.points,
      answers: [],
      choices: [],
      correct_choice_labels: [],
      select_all: false,
      rubric: [],
      answer_images: [],
      // Empty code removes it; null would leave it on the question.
      answer_code: before.answer_code
        ? { ...before.answer_code, text: '' }
        : null,
      space: 'auto',
    };
    showParts(parent, [first, second], version, second.source_line);
    setUndo({
      message: `Question ${number} now has parts ${number}a and ${number}b; its answer moved to ${number}a.`,
      restore: [
        before,
        { ...first, remove: true },
        { ...second, remove: true },
      ],
    });
  }

  /** Add part: the next letter after the question's parts. */
  function addPart(question: Question, version: string) {
    const before =
      edits[question.source_line!] ?? questionDraft(question, version);
    const part = blankPart(question.source_line!, version);
    const parts = (question.subquestions ?? []).map(
      (item) => edits[item.source_line!]?.points ?? item.points
    );
    showParts(
      { ...before, points: sumPoints([...parts, part.points]) },
      [part],
      version,
      part.source_line
    );
  }

  const groups = useMemo(() => {
    function orderedQuestions(
      questions: Question[],
      version: string,
      parent: number | null = null
    ): Question[] {
      const order =
        metadata.question_orders.find(
          (order) =>
            order.version === version && order.parent_source_line === parent
        )?.source_lines ?? [];
      const positions = new Map(order.map((line, index) => [line, index]));
      return questions
        .filter((question) => !edits[question.source_line!]?.remove)
        .toSorted(
          (a, b) =>
            (positions.get(a.source_line!) ?? order.length) -
            (positions.get(b.source_line!) ?? order.length)
        )
        .map((question) => ({
          ...question,
          prompt: edits[question.source_line!]?.prompt ?? question.prompt,
          points: edits[question.source_line!]?.points ?? question.points,
          choices: edits[question.source_line!]?.choices ?? question.choices,
          correct_choice_labels:
            edits[question.source_line!]?.correct_choice_labels ??
            question.correct_choice_labels,
          select_all:
            edits[question.source_line!]?.select_all ?? question.select_all,
          subquestions: orderedQuestions(
            [
              ...(question.subquestions ?? []),
              ...(parent === null
                ? (addedParts[question.source_line!] ?? [])
                : []),
            ],
            version,
            question.source_line!
          ),
        }));
    }
    return versions.map(({ key, label, original_label }) => ({
      key,
      label,
      questions: orderedQuestions(
        [
          ...(original_label === null
            ? []
            : original_label
              ? (baseline.preview.document.version_questions?.[
                  original_label
                ] ?? [])
              : baseline.preview.document.questions),
          ...(added[key] ?? []),
        ],
        key
      ),
    }));
  }, [
    versions,
    metadata.question_orders,
    edits,
    baseline.preview,
    added,
    addedParts,
  ]);
  const entries = useMemo(() => questionOutlineEntries(groups), [groups]);
  useEffect(
    () => onOutlineChange(entries, version),
    [entries, version, onOutlineChange]
  );

  const versionEntries = useMemo(
    () => entries.filter((entry) => entry.version === version),
    [entries, version]
  );
  useOutlineTracking({
    entries: versionEntries,
    targetId: questionTargetId,
    paused: compact || !!scrollElementRef,
    onActiveChange,
  });

  const activeEntryKeys = useMemo(
    () =>
      new Map(
        versionEntries
          .filter((entry) => entry.line !== null)
          .map((entry) => [entry.line, entry.key])
      ),
    [versionEntries]
  );
  const updateVisibleQuestion = useCallback(
    (sourceLine: number) => {
      const key = activeEntryKeys.get(sourceLine);
      if (key) onActiveChange(key);
    },
    [activeEntryKeys, onActiveChange]
  );

  const [navigation, setNavigation] = useState<{
    version: string;
    line: number | null;
    rubricPath?: number[] | null;
  } | null>(null);
  useImperativeHandle(
    ref,
    () => ({
      navigate(entry) {
        setVersion(entry.version);
        openContaining(entry.version, entry.line);
        setNavigation({ ...entry });
      },
      navigateError(location) {
        const target = validationQuestionTarget(location, groups);
        if (!target) return false;
        setVersion(target.version);
        openContaining(target.version, target.line);
        setNavigation(target);
        return true;
      },
      addQuestion,
      retry() {
        onPending();
        setRetry((value) => value + 1);
      },
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [groups, version]
  );
  useLayoutEffect(() => {
    if (!navigation || navigation.line === null) return;
    const targetLine = navigation.line;
    let firstFrame = 0;
    let secondFrame = 0;
    function focusTarget() {
      // Looked for in this editor only: another page of the assignment can be
      // kept, hidden, with the same questions.
      let target =
        editorRef.current?.querySelector<HTMLElement>(
          `[id="visual-question-${targetLine}"]`
        ) ?? null;
      if (!target) return false;
      for (const index of navigation?.rubricPath ?? []) {
        const item: HTMLElement | null = target.querySelector(
          `[data-rubric-list] > [data-rubric-index="${index}"]`
        );
        if (!item) break;
        target = item;
      }
      questionListRef.current?.scrollToElement(target);
      const field = navigation?.rubricPath
        ? (target.querySelector<HTMLInputElement>(
            'input[type="number"]:not(:disabled)'
          ) ??
          target.querySelector<HTMLTextAreaElement>('textarea:not(:disabled)'))
        : target.querySelector<HTMLTextAreaElement>('textarea:not(:disabled)');
      field?.focus({ preventScroll: true });
      setNavigation(null);
      return true;
    }
    firstFrame = requestAnimationFrame(() => {
      if (focusTarget()) return;
      questionListRef.current?.scrollTo(targetLine);
      secondFrame = requestAnimationFrame(() => focusTarget());
    });
    return () => {
      cancelAnimationFrame(firstFrame);
      cancelAnimationFrame(secondFrame);
    };
  }, [navigation]);

  /** Open the top-level question that holds `line` (it or one of its parts). */
  function openContaining(target: string, line: number | null) {
    if (line === null) return;
    const holds = (question: Question): boolean =>
      question.source_line === line || !!question.subquestions?.some(holds);
    const top = groups
      .find((group) => group.key === target)
      ?.questions.find(holds);
    setOpen({ version: target, line: top?.source_line ?? line });
  }

  const activeGroup = groups.find((group) => group.key === version);
  const questionCounts = useMemo(
    () =>
      Object.fromEntries(
        groups.map((group) => [group.key, group.questions.length])
      ),
    [groups]
  );

  function openLine(target: string, questions: Question[]) {
    return open?.version === target
      ? open.line
      : (questions[0]?.source_line ?? null);
  }

  function renderQuestions(
    questions: Question[],
    version: string,
    parent: number | null = null,
    prefix = ''
  ) {
    return (
      <SortableQuestionList
        ref={parent === null ? questionListRef : undefined}
        questions={questions}
        disabled={disabled || structureLocked}
        compact={compact}
        scrollElementRef={parent === null ? scrollElementRef : undefined}
        offsetElementRef={parent === null ? editorHeaderRef : undefined}
        stickyElementRef={parent === null ? versionBarRef : undefined}
        onVisibleQuestionChange={
          parent === null ? updateVisibleQuestion : undefined
        }
        labelPrefix={prefix}
        onDraggingChange={(dragging) =>
          setDraggingParent(dragging ? parent : undefined)
        }
        onMove={(source_lines) => {
          revision.current += 1;
          onPending();
          setMetadata({
            ...metadata,
            question_orders: [
              ...metadata.question_orders.filter(
                (order) =>
                  order.version !== version ||
                  order.parent_source_line !== parent
              ),
              { version, parent_source_line: parent, source_lines },
            ],
          });
        }}
        renderQuestion={(question, index, dragHandle) => {
          const edit =
            edits[question.source_line!] ?? questionDraft(question, version);
          const number = questionNumber(prefix, index);
          const label = `Question ${number}`;
          const outlineKey = questionOutlineKey(version, question);
          const sameQuestion = (item: {
            question_id: string;
            version?: string | null;
          }) =>
            item.question_id === question.id &&
            (item.version ?? '') === version;
          const field = fields?.find(sameQuestion);
          return (
            <div
              onFocusCapture={(event) => {
                if (
                  event.target.closest('section')?.id ===
                  `visual-question-${question.source_line}`
                )
                  onActiveChange(outlineKey);
              }}
            >
              <VisualQuestionEditor
                edit={edit}
                view={view}
                label={label}
                collapsed={
                  parent === null &&
                  question.source_line !== openLine(version, questions)
                }
                onToggle={
                  parent === null
                    ? () =>
                        setOpen({
                          version,
                          line:
                            question.source_line ===
                            openLine(version, questions)
                              ? null
                              : question.source_line!,
                        })
                    : undefined
                }
                error={outlineKey === errorKey ? validationError : undefined}
                parts={
                  question.subquestions?.length ? (
                    <div
                      hidden={
                        compact && draggingParent !== question.source_line
                      }
                      className={compact ? 'pt-2' : undefined}
                    >
                      {renderQuestions(
                        question.subquestions,
                        version,
                        question.source_line!,
                        number
                      )}
                      {!structureLocked && !compact && (
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          className="mt-3 w-full border-dashed"
                          data-tone="green"
                          disabled={disabled}
                          onClick={() => addPart(question, version)}
                        >
                          <Plus aria-hidden="true" />
                          Add part {number}
                          {partLetter(question.subquestions.length)}
                        </Button>
                      )}
                    </div>
                  ) : undefined
                }
                onAddParts={
                  parent === null && !structureLocked
                    ? () => splitIntoParts(question, version, number)
                    : undefined
                }
                partsLabel={`${number}a, ${number}b`}
                dragHandle={view === 'answers' ? null : dragHandle}
                compact={compact}
                deferOffscreen={!scrollElementRef && parent === null}
                disabled={disabled}
                isPart={parent !== null}
                onChange={change}
                onRemove={
                  structureLocked
                    ? undefined
                    : () => {
                        change({ ...edit, remove: true });
                        setUndo({
                          message: `${label} deleted.${ownPdf ? ' Its answer box goes too when you save.' : ''}`,
                          restore: [{ ...edit, remove: false }],
                        });
                      }
                }
                // The check is of the saved key, so a changed question's
                // note would be out of date.
                problems={
                  // They are about answers and rubrics.
                  view === 'questions' || edits[question.source_line!]
                    ? undefined
                    : problems
                        ?.filter(sameQuestion)
                        .map((problem) => problem.message)
                }
                writtenChoices={
                  // Only while the text is as saved: turning the options
                  // into choices also takes them out of the text.
                  field?.choices.length &&
                  !question.choices?.length &&
                  edit.prompt === question.prompt
                    ? { prompt: field.prompt, choices: field.choices }
                    : undefined
                }
                notice={
                  ownPdf && question.source_line! < 0
                    ? edit.from_parent
                      ? `Keeps the answer box of Question ${prefix}.`
                      : 'No answer box yet: draw it on the Outline page after saving.'
                    : undefined
                }
              />
            </div>
          );
        }}
      />
    );
  }

  return (
    <div ref={editorRef} id="visual-editor" className="space-y-6">
      <div
        ref={editorHeaderRef}
        hidden={view === 'answers'}
        className="space-y-4 pt-4"
      >
        <Label className="block space-y-2 text-sm leading-normal">
          <span>Title</span>
          <Input
            value={metadata.title}
            disabled={disabled}
            onChange={(event) =>
              changeMetadata(() => ({ title: event.target.value }))
            }
          />
        </Label>
        <div className="space-y-2">
          <Label className="block space-y-2 text-sm leading-normal">
            <span>Instructions</span>
            <Textarea
              value={metadata.instructions}
              disabled={disabled}
              onChange={(event) =>
                changeMetadata(() => ({ instructions: event.target.value }))
              }
            />
          </Label>
          <InstructionsPicture
            image={metadata.instructions_image}
            disabled={disabled}
            onChange={(change) =>
              changeMetadata((latest) => ({
                instructions_image: { ...latest.instructions_image, ...change },
              }))
            }
          />
        </div>
        <PageSetup
          values={metadata}
          disabled={disabled}
          open={setupOpen}
          onOpenChange={onSetupOpenChange}
          sheetName={sheetName}
          onSheetName={onSheetNameChange}
          onSeePages={onSeePages}
          onChange={changeMetadata}
          scrollElementRef={scrollElementRef}
          styleId={styleId}
        />
      </div>
      {(view !== 'answers' || versions.length > 1) && (
        <VersionBar
          ref={versionBarRef}
          versions={versions}
          questionCounts={questionCounts}
          selected={version}
          disabled={disabled}
          // Versions of a PDF assignment are made on the Outline page.
          structureLocked={structureLocked || ownPdf}
          onSelect={setVersion}
          onChange={(versions) => {
            revision.current += 1;
            onPending();
            setMetadata({ ...metadata, versions });
          }}
        />
      )}
      {view !== 'answers' &&
        activeGroup &&
        activeGroup.questions.length > 0 && (
          <PointsTotalBar
            questions={activeGroup.questions}
            versionLabel={activeGroup.label}
            usualTotal={usualTotal}
            disabled={disabled}
            canUndo={lastBalance?.version === activeGroup.key}
            onApply={(result) => {
              const { edits: balanced, before } = balancedEdits(
                activeGroup.questions,
                result,
                (question) =>
                  edits[question.source_line!] ??
                  questionDraft(question, activeGroup.key)
              );
              changeMany(balanced);
              setLastBalance({ version: activeGroup.key, before });
            }}
            onUndo={() => {
              if (!lastBalance) return;
              changeMany(
                undoBalance(lastBalance.before, (line) => edits[line])
              );
              setLastBalance(null);
            }}
          />
        )}
      {undo && (
        <p
          role="status"
          className="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted-foreground"
        >
          <span>{undo.message}</span>
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={disabled}
            onClick={() => {
              changeMany(undo.restore);
              setUndo(null);
            }}
          >
            Undo
          </Button>
        </p>
      )}
      {activeGroup &&
        (activeGroup.questions.length ? (
          <div className="space-y-4">
            {renderQuestions(activeGroup.questions, activeGroup.key)}
            {!structureLocked && (
              <Button
                type="button"
                variant="outline"
                className="w-full border-dashed"
                data-tone="green"
                disabled={disabled}
                onClick={addQuestion}
              >
                <Plus aria-hidden="true" />
                Add question
              </Button>
            )}
          </div>
        ) : (
          <div className="flex flex-col items-center gap-3 border border-dashed px-4 py-10 text-center text-sm text-muted-foreground">
            <p>
              {activeGroup.label
                ? `Version ${activeGroup.label} has no questions yet.`
                : 'This answer key has no questions yet.'}
            </p>
            {!structureLocked && (
              <Button
                type="button"
                variant="outline"
                data-tone="green"
                disabled={disabled}
                onClick={addQuestion}
              >
                <Plus aria-hidden="true" />
                Add question
              </Button>
            )}
          </div>
        ))}
    </div>
  );
});
