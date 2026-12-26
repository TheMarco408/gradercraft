/**
 * One question (or part) in the visual editor: its text, points, answer,
 * answer space and rubric, or the half of them its page is about.
 */
import {
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from 'react';
import { CircleAlert, ListTree, Plus, Trash2, X } from 'lucide-react';
import { POINT_STEP, isWholeOrHalf } from '@/lib/points';
import { rescaleRubric } from '@/lib/rubric-points';
import {
  MAX_CHOICES,
  MIN_CHOICES,
  answerTypeChange,
  answerTypeOf,
  choiceCountChange,
  choicesLost,
  removeChoiceChange,
  typeLost,
  type AnswerType,
  type WrittenChoices,
} from '@/lib/answer-type';
import type { QuestionEdit } from '@/api/queries';
import { GradingText } from './grading-text';
import { QuestionCode, QuestionPictures } from './question-pictures';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from './ui/alert-dialog';
import { Button } from './ui/button';
import { Input } from './ui/input';
import { Label } from './ui/label';
import { Checkbox } from './ui/checkbox';
import { Textarea } from './ui/textarea';
import { RubricEditor } from './rubric-editor';
import { AnswerSpaceField } from './answer-space-field';
import { QuestionMediaEditor } from './question-media-editor';
import {
  compactQuestionRowClassName,
  QuestionRowHeading,
} from './question-row-heading';

const deferredQuestionStyle = {
  contentVisibility: 'auto',
  containIntrinsicSize: 'auto 32rem',
} satisfies CSSProperties;

/**
 * Which half of the answer key the editor shows: `questions` is what students
 * see (wording, answer type, space), `answers` is what graders need (answers
 * and rubrics), and `full` is both, for a paper printed from the teacher's own
 * PDF. What a view leaves out stays in the edit, so saving never drops it.
 */
export type EditorView = 'questions' | 'answers' | 'full';

const ANSWER_TYPES: { type: AnswerType; label: string }[] = [
  { type: 'written', label: 'Written' },
  { type: 'choice', label: 'Multiple choice' },
  { type: 'all', label: 'Select all that apply' },
];

function PointsField({
  edit,
  disabled,
  onChange,
}: {
  edit: QuestionEdit;
  disabled: boolean;
  onChange: (change: Partial<QuestionEdit>) => void;
}) {
  const [input, setInput] = useState(String(edit.points));
  const baseline = useRef({ points: edit.points, rubric: edit.rubric });
  return (
    <Label className="flex shrink-0 items-center gap-1.5 text-sm leading-normal">
      <span className="sr-only">Points</span>
      <Input
        type="number"
        min="0"
        step={POINT_STEP}
        required
        className="w-16 text-end tabular-nums"
        value={input}
        disabled={disabled}
        onFocus={() => {
          baseline.current = { points: edit.points, rubric: edit.rubric };
        }}
        onChange={(event) => {
          const value = event.target.value;
          setInput(value);
          const points = Number(value);
          if (value.trim() && isWholeOrHalf(points) && points !== edit.points)
            onChange({
              points,
              rubric: rescaleRubric(
                baseline.current.rubric,
                baseline.current.points,
                points
              ),
            });
        }}
        onBlur={() => setInput(String(edit.points))}
      />
      <span aria-hidden="true" className="text-muted-foreground">
        pts
      </span>
    </Label>
  );
}

/** The question's answer type and, for choices, how many there are. Asks
 * before a change that would delete something the teacher wrote. */
function AnswerTypeFields({
  edit,
  disabled,
  writtenChoices,
  onChange,
}: {
  edit: QuestionEdit;
  disabled: boolean;
  writtenChoices?: WrittenChoices;
  /** `lost` says what the change deletes, or is null when nothing is. */
  onChange: (change: Partial<QuestionEdit>, lost: string | null) => void;
}) {
  const current = answerTypeOf(edit);
  const choices = edit.choices ?? [];
  return (
    <>
      <div
        role="group"
        aria-label="Answer type"
        className="flex flex-wrap border border-border"
      >
        {ANSWER_TYPES.map(({ type, label }) => (
          <Button
            key={type}
            type="button"
            size="sm"
            variant={type === current ? 'secondary' : 'ghost'}
            aria-pressed={type === current}
            disabled={disabled}
            onClick={() => {
              if (type !== current)
                onChange(
                  answerTypeChange(edit, type, writtenChoices),
                  typeLost(edit, type, writtenChoices)
                );
            }}
          >
            {label}
          </Button>
        ))}
      </div>
      {!!choices.length && (
        <Label className="flex items-center gap-2 text-sm leading-normal">
          <span>Number of choices</span>
          <select
            className="h-8 rounded-md border border-input bg-background px-2 tabular-nums disabled:opacity-50"
            value={choices.length}
            disabled={disabled}
            onChange={(event) => {
              const count = Number(event.target.value);
              onChange(
                choiceCountChange(edit, count),
                choicesLost(edit, choices.slice(count))
              );
            }}
          >
            {Array.from(
              { length: MAX_CHOICES - MIN_CHOICES + 1 },
              (_, index) => index + MIN_CHOICES
            ).map((count) => (
              <option key={count} value={count}>
                {count}
              </option>
            ))}
          </select>
        </Label>
      )}
    </>
  );
}

/** The choices: their text where questions are written, and which ones are
 * correct where answers are. */
function ChoiceFields({
  edit,
  view,
  disabled,
  checked,
  onChange,
  onRemove,
}: {
  edit: QuestionEdit;
  view: EditorView;
  disabled: boolean;
  /** The key check already says below that none is correct. */
  checked: boolean;
  onChange: (change: Partial<QuestionEdit>) => void;
  onRemove: (index: number) => void;
}) {
  const choices = edit.choices ?? [];
  const correct = edit.correct_choice_labels ?? [];
  return (
    <>
      <ul className="space-y-2">
        {choices.map((choice, index) => (
          <li key={choice.label} className="flex items-center gap-2">
            <span
              aria-hidden="true"
              className="w-5 shrink-0 text-center font-medium"
            >
              {choice.label}
            </span>
            {view === 'answers' ? (
              <div className="min-w-0 flex-1">
                <GradingText>
                  {choice.text || `Choice ${choice.label}`}
                </GradingText>
              </div>
            ) : (
              <Label className="block min-w-0 flex-1 leading-normal">
                <span className="sr-only">Choice {choice.label}</span>
                <Input
                  value={choice.text}
                  disabled={disabled}
                  // A choice left blank is saved as "Choice A".
                  placeholder={`Choice ${choice.label}`}
                  onChange={(event) =>
                    onChange({
                      choices: choices.map((value, i) =>
                        i === index
                          ? { ...value, text: event.target.value }
                          : value
                      ),
                    })
                  }
                />
              </Label>
            )}
            {view !== 'questions' && (
              <Label className="flex min-h-8 shrink-0 items-center gap-1.5 px-1 text-sm leading-normal">
                <Checkbox
                  checked={correct.includes(choice.label)}
                  disabled={disabled}
                  aria-label={`Choice ${choice.label} is correct`}
                  onCheckedChange={(checked) =>
                    onChange({
                      correct_choice_labels: checked
                        ? [...correct, choice.label]
                        : correct.filter((label) => label !== choice.label),
                    })
                  }
                />
                <span aria-hidden="true">Correct</span>
              </Label>
            )}
            {view !== 'answers' && (
              <Button
                type="button"
                variant="ghost"
                size="icon"
                data-tone="red"
                disabled={disabled || choices.length <= MIN_CHOICES}
                aria-label={`Remove choice ${choice.label}`}
                title={
                  choices.length <= MIN_CHOICES
                    ? 'Multiple choice needs at least two choices'
                    : 'Remove choice'
                }
                onClick={() => onRemove(index)}
              >
                <X aria-hidden="true" />
              </Button>
            )}
          </li>
        ))}
      </ul>
      {view !== 'questions' && !correct.length && !checked && (
        <p className="text-sm text-destructive">
          No correct choice yet. Answers to this question are not scored until
          you choose one.
        </p>
      )}
      {view !== 'questions' && correct.length > 1 && !edit.select_all && (
        <p className="text-sm text-muted-foreground">
          Students must pick all {correct.length} correct choices. To print
          “Select all that apply.” with the question, change its answer type to
          Select all that apply{view === 'answers' ? ' on Questions' : ''}.
        </p>
      )}
      {view !== 'answers' && (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          data-tone="green"
          disabled={disabled || choices.length >= MAX_CHOICES}
          onClick={() => onChange(choiceCountChange(edit, choices.length + 1))}
        >
          <Plus aria-hidden="true" />
          Add choice
        </Button>
      )}
    </>
  );
}

/** The answers a written question expects, with their picture and code. */
function WrittenAnswerFields({
  edit,
  disabled,
  onChange,
}: {
  edit: QuestionEdit;
  disabled: boolean;
  onChange: (change: Partial<QuestionEdit>) => void;
}) {
  return (
    <>
      {/* With no answer yet, one empty field shows the grey placeholder;
              typing in it makes the answer. Left empty, graders rely on the
              rubric. */}
      <ul className="space-y-2">
        {(edit.answers.length ? edit.answers : ['']).map((answer, index) => (
          <li key={index} className="flex items-start gap-2">
            <Label className="block min-w-0 flex-1 leading-normal">
              <span className="sr-only">
                Expected answer
                {edit.answers.length > 1 ? ` ${index + 1}` : ''}
              </span>
              <Textarea
                value={answer}
                disabled={disabled}
                placeholder="Expected answer"
                className="min-h-8"
                onChange={(event) =>
                  onChange({
                    answers: edit.answers.length
                      ? edit.answers.map((value, i) =>
                          i === index ? event.target.value : value
                        )
                      : [event.target.value],
                  })
                }
              />
            </Label>
            {edit.answers.length > 0 && (
              <Button
                type="button"
                variant="ghost"
                size="icon"
                data-tone="red"
                disabled={disabled}
                aria-label={`Remove expected answer${edit.answers.length > 1 ? ` ${index + 1}` : ''}`}
                title="Remove answer"
                onClick={() =>
                  onChange({
                    answers: edit.answers.filter((_, i) => i !== index),
                  })
                }
              >
                <X aria-hidden="true" />
              </Button>
            )}
          </li>
        ))}
      </ul>
      {edit.answers.length > 0 && (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          data-tone="green"
          disabled={disabled}
          onClick={() => onChange({ answers: [...edit.answers, ''] })}
        >
          <Plus aria-hidden="true" />
          Add another answer
        </Button>
      )}
      <QuestionMediaEditor
        answer
        edit={edit}
        disabled={disabled}
        onChange={onChange}
      />
    </>
  );
}

/** The Answer section of a question: its type, choices and correct answer, as
 * far as the view shows them. */
function AnswerFields({
  edit,
  view,
  disabled,
  checked,
  writtenChoices,
  onChange,
}: {
  edit: QuestionEdit;
  view: EditorView;
  disabled: boolean;
  /** The key check already says something about this question below. */
  checked: boolean;
  writtenChoices?: WrittenChoices;
  onChange: (change: Partial<QuestionEdit>) => void;
}) {
  const headingId = useId();
  const type = answerTypeOf(edit);
  // A change waiting for the teacher, because it deletes something.
  const [asking, setAsking] = useState<{
    change: Partial<QuestionEdit>;
    lost: string;
  } | null>(null);
  function ask(change: Partial<QuestionEdit>, lost: string | null) {
    if (lost) setAsking({ change, lost });
    else onChange(change);
  }
  return (
    <section aria-labelledby={headingId} className="space-y-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <h4
          id={headingId}
          data-kind="answer"
          className="gc-section-title font-medium"
        >
          {view === 'questions' ? 'Answer type' : 'Answer'}
        </h4>
        {view === 'answers' ? (
          <span className="text-sm text-muted-foreground">
            {ANSWER_TYPES.find((option) => option.type === type)?.label}
          </span>
        ) : (
          <AnswerTypeFields
            edit={edit}
            disabled={disabled}
            writtenChoices={writtenChoices}
            onChange={ask}
          />
        )}
      </div>
      {writtenChoices && type === 'written' && (
        <p className="text-sm text-muted-foreground">
          {view === 'questions'
            ? 'The choices are written in the question. Press Multiple choice to give each one its own field.'
            : view === 'answers'
              ? 'The choices are written in the question. Type the letter of the correct one, or choose Multiple choice on Questions first.'
              : 'The options are written in the question. Press Multiple choice to pick the correct one.'}
        </p>
      )}
      {type !== 'written' ? (
        <ChoiceFields
          edit={edit}
          view={view}
          disabled={disabled}
          checked={checked}
          onChange={onChange}
          onRemove={(index) =>
            ask(
              removeChoiceChange(edit, index),
              choicesLost(edit, [edit.choices![index]])
            )
          }
        />
      ) : (
        view !== 'questions' && (
          <WrittenAnswerFields
            edit={edit}
            disabled={disabled}
            onChange={onChange}
          />
        )
      )}
      <AlertDialog
        open={!!asking}
        onOpenChange={(open) => {
          if (!open) setAsking(null);
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Change the answer?</AlertDialogTitle>
            <AlertDialogDescription>{asking?.lost}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep it</AlertDialogCancel>
            <AlertDialogAction
              type="button"
              variant="warning"
              onClick={() => {
                if (asking) onChange(asking.change);
                setAsking(null);
              }}
            >
              Delete and change
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </section>
  );
}

export function VisualQuestionEditor({
  edit,
  label,
  view = 'full',
  error,
  parts,
  dragHandle,
  compact,
  deferOffscreen,
  disabled,
  isPart = false,
  collapsed,
  onToggle,
  onChange,
  onRemove,
  onAddParts,
  partsLabel,
  notice,
  problems,
  writtenChoices,
}: {
  edit: QuestionEdit;
  label: string;
  view?: EditorView;
  /** A note under the heading, such as a new question's missing answer box. */
  notice?: ReactNode;
  /** What the key check says about the saved question. */
  problems?: string[];
  writtenChoices?: WrittenChoices;
  /** Closed: only the heading row shows. Questions open one at a time. */
  collapsed?: boolean;
  /** Set to let the heading open and close the question. */
  onToggle?: () => void;
  /** A part takes its answer space in lines and cannot start a new page. */
  isPart?: boolean;
  error?: string;
  parts?: ReactNode;
  dragHandle: ReactNode;
  compact: boolean;
  deferOffscreen: boolean;
  disabled: boolean;
  onChange: (edit: QuestionEdit) => void;
  onRemove?: () => void;
  /** Set on a question that may be split into parts. */
  onAddParts?: () => void;
  /** The parts Add parts makes, such as "3a, 3b". */
  partsLabel?: string;
}) {
  const promptId = useId();
  const bodyId = useId();
  const folded = !compact && !!collapsed;
  // A picture finishes uploading after later typing; merge into the newest edit.
  const latest = useRef(edit);
  useLayoutEffect(() => {
    latest.current = edit;
  }, [edit]);
  function update(change: Partial<QuestionEdit>) {
    latest.current = { ...latest.current, ...change };
    onChange(latest.current);
  }
  return (
    <section
      id={`visual-question-${edit.source_line}`}
      style={
        !compact && !folded && deferOffscreen
          ? deferredQuestionStyle
          : undefined
      }
      className={`scroll-mt-20 ${compact ? compactQuestionRowClassName : 'gc-qcard border bg-background'} ${error ? 'border-destructive' : ''}`}
      data-error={error ? '' : undefined}
      aria-label={label}
    >
      <div
        className={
          compact
            ? 'flex items-center gap-2'
            : `gc-qcard-head flex items-center gap-2 bg-muted/40 py-1 ps-1 pe-2 ${folded ? '' : 'border-b'}`
        }
      >
        <QuestionRowHeading
          label={label}
          prompt={compact || folded ? edit.prompt : undefined}
          handle={dragHandle}
          expanded={!folded}
          controls={bodyId}
          onToggle={compact ? undefined : onToggle}
        />
        {!compact && (
          <>
            {view === 'answers' ? (
              <span className="shrink-0 px-1 text-sm text-muted-foreground tabular-nums">
                {edit.points} {edit.points === 1 ? 'point' : 'points'}
              </span>
            ) : (
              <PointsField edit={edit} disabled={disabled} onChange={update} />
            )}
            {onRemove && (
              // In sight on every question, not in a menu; the
              // editor offers Undo after a delete.
              <Button
                type="button"
                variant="ghost"
                size="icon"
                data-tone="red"
                disabled={disabled}
                aria-label={`Delete ${label}`}
                title={`Delete ${label}`}
                onClick={onRemove}
              >
                <Trash2 aria-hidden="true" />
              </Button>
            )}
          </>
        )}
      </div>
      {notice && !compact && !folded && (
        <p className="border-b px-4 py-2 text-sm text-muted-foreground">
          {notice}
        </p>
      )}
      {error && !compact && (
        <p className="flex gap-2 border-b bg-destructive/10 px-4 py-2 text-sm text-destructive">
          <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          {error}
        </p>
      )}
      <div
        id={bodyId}
        hidden={folded}
        className={compact ? 'ps-4' : 'space-y-6 p-4'}
      >
        {view === 'answers' && (
          // For reference: the wording is changed on the Questions page.
          <div className="space-y-3">
            <GradingText>{edit.prompt || 'No question text yet'}</GradingText>
            <QuestionCode code={edit.code} />
            <QuestionPictures images={edit.images ?? []} sized={false} />
          </div>
        )}
        <div hidden={compact || view === 'answers'}>
          <QuestionMediaEditor
            edit={edit}
            disabled={disabled}
            onChange={update}
          >
            <div className="space-y-2">
              <Label htmlFor={promptId} className="font-medium">
                Question
              </Label>
              <Textarea
                id={promptId}
                value={edit.prompt}
                disabled={disabled}
                placeholder="What should students answer?"
                onChange={(event) => update({ prompt: event.target.value })}
              />
            </div>
          </QuestionMediaEditor>
        </div>
        {parts ? (
          <div className="space-y-3">
            <div hidden={compact || view === 'answers'}>
              <AnswerSpaceField
                kind="parent"
                space={edit.space}
                newPage={!!edit.new_page}
                disabled={disabled}
                onChange={update}
              />
            </div>
            <h4 hidden={compact} className="font-medium">
              Parts
            </h4>
            {parts}
          </div>
        ) : (
          <div hidden={compact} className="space-y-6">
            <AnswerFields
              edit={edit}
              view={view}
              disabled={disabled}
              checked={!!problems?.length}
              writtenChoices={writtenChoices}
              onChange={update}
            />
            {view !== 'answers' && !edit.choices?.length && (
              <AnswerSpaceField
                kind={isPart ? 'part' : 'question'}
                space={edit.space}
                newPage={!!edit.new_page}
                disabled={disabled}
                onChange={update}
              />
            )}
            {view !== 'questions' && (
              <RubricEditor
                rubric={edit.rubric}
                points={edit.points}
                disabled={disabled}
                onChange={(rubric) => update({ rubric })}
              />
            )}
            {onAddParts && !isPart && (
              <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t pt-4">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  data-tone="green"
                  disabled={disabled}
                  onClick={onAddParts}
                >
                  <ListTree aria-hidden="true" />
                  Add parts ({partsLabel})
                </Button>
                <span className="text-sm text-muted-foreground">
                  {view === 'questions'
                    ? 'Its answer and rubric, if it has them, move to the first part.'
                    : 'The answer and rubric above move to the first part.'}
                </span>
              </div>
            )}
          </div>
        )}
      </div>
      {!compact &&
        problems?.map((problem) => (
          <p
            key={problem}
            className="flex gap-2 border-t px-4 py-2 text-sm text-destructive"
          >
            <CircleAlert
              className="mt-0.5 size-4 shrink-0"
              aria-hidden="true"
            />
            This question {problem}.
          </p>
        ))}
    </section>
  );
}
