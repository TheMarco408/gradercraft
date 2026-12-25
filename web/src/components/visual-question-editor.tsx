/**
 * One question (or part) in the visual editor: its text, points, answer,
 * answer space and rubric.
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
import type { AnswerField, QuestionEdit } from '@/api/queries';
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

/** Options still written in a question's text, and the text without them. */
type WrittenChoices = Pick<AnswerField, 'prompt' | 'choices'>;

const choiceLabels = Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZ');

function removeChoice(edit: QuestionEdit, index: number) {
  const choices = edit.choices ?? [];
  const correct = edit.correct_choice_labels ?? [];
  const kept = choices.filter((_, i) => i !== index);
  return {
    choices: kept.map((choice, i) => ({ ...choice, label: choiceLabels[i] })),
    correct_choice_labels: kept.flatMap((choice, i) =>
      correct.includes(choice.label) ? [choiceLabels[i]] : []
    ),
  };
}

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

function AnswerFields({
  edit,
  disabled,
  writtenChoices,
  onChange,
}: {
  edit: QuestionEdit;
  disabled: boolean;
  writtenChoices?: WrittenChoices;
  onChange: (change: Partial<QuestionEdit>) => void;
}) {
  const headingId = useId();
  const choices = edit.choices ?? [];
  const correct = edit.correct_choice_labels ?? [];
  const multipleChoice = !!choices.length;
  return (
    <section aria-labelledby={headingId} className="space-y-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <h4
          id={headingId}
          data-kind="answer"
          className="gc-section-title font-medium"
        >
          Answer
        </h4>
        <div
          role="group"
          aria-label="Answer type"
          className="flex border border-border"
        >
          {[
            { choices: false, label: 'Written' },
            { choices: true, label: 'Multiple choice' },
          ].map((option) => (
            <Button
              key={option.label}
              type="button"
              size="sm"
              variant={
                option.choices === multipleChoice ? 'secondary' : 'ghost'
              }
              aria-pressed={option.choices === multipleChoice}
              disabled={disabled}
              onClick={() => {
                if (option.choices === multipleChoice) return;
                if (option.choices && writtenChoices) {
                  // The options move out of the text, and a typed letter
                  // ("B") stays marked as the correct one.
                  const typed = edit.answers.map((answer) =>
                    answer.trim().toUpperCase()
                  );
                  onChange({
                    prompt: writtenChoices.prompt,
                    choices: writtenChoices.choices.map(({ label, text }) => ({
                      label,
                      text,
                    })),
                    correct_choice_labels: writtenChoices.choices
                      .map((choice) => choice.label)
                      .filter((label) => typed.includes(label)),
                    answers: [],
                  });
                  return;
                }
                onChange(
                  option.choices
                    ? {
                        choices: [
                          // Empty: the fields show grey hint text, and a
                          // choice left blank is saved as "Choice A".
                          { label: 'A', text: '' },
                          { label: 'B', text: '' },
                        ],
                        correct_choice_labels: ['A'],
                        answers: [],
                      }
                    : {
                        choices: [],
                        correct_choice_labels: [],
                        answers: [''],
                      }
                );
              }}
            >
              {option.label}
            </Button>
          ))}
        </div>
      </div>
      {writtenChoices && !multipleChoice && (
        <p className="text-sm text-muted-foreground">
          The options are written in the question. Press Multiple choice to pick
          the correct one.
        </p>
      )}
      {multipleChoice ? (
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
                <Label className="block min-w-0 flex-1 leading-normal">
                  <span className="sr-only">Choice {choice.label}</span>
                  <Input
                    value={choice.text}
                    disabled={disabled}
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
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  disabled={disabled || choices.length <= 2}
                  aria-label={`Remove choice ${choice.label}`}
                  title={
                    choices.length <= 2
                      ? 'Multiple choice needs at least two choices'
                      : 'Remove choice'
                  }
                  onClick={() => onChange(removeChoice(edit, index))}
                >
                  <X aria-hidden="true" />
                </Button>
              </li>
            ))}
          </ul>
          {!correct.length && (
            <p className="text-sm text-destructive">
              Mark at least one choice as correct.
            </p>
          )}
          <Button
            type="button"
            variant="ghost"
            size="sm"
            data-tone="green"
            disabled={disabled || choices.length >= choiceLabels.length}
            onClick={() => {
              onChange({
                choices: [
                  ...choices,
                  { label: choiceLabels[choices.length], text: '' },
                ],
              });
            }}
          >
            <Plus aria-hidden="true" />
            Add choice
          </Button>
        </>
      ) : (
        <>
          {/* With no answer yet, one empty field shows the grey placeholder;
              typing in it makes the answer. Left empty, graders rely on the
              rubric. */}
          <ul className="space-y-2">
            {(edit.answers.length ? edit.answers : ['']).map(
              (answer, index) => (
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
              )
            )}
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
      )}
    </section>
  );
}

export function VisualQuestionEditor({
  edit,
  label,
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
            <PointsField edit={edit} disabled={disabled} onChange={update} />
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
        <div hidden={compact}>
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
            <div hidden={compact}>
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
              disabled={disabled}
              writtenChoices={writtenChoices}
              onChange={update}
            />
            {!edit.choices?.length && (
              <AnswerSpaceField
                kind={isPart ? 'part' : 'question'}
                space={edit.space}
                newPage={!!edit.new_page}
                disabled={disabled}
                onChange={update}
              />
            )}
            <RubricEditor
              rubric={edit.rubric}
              points={edit.points}
              disabled={disabled}
              onChange={(rubric) => update({ rubric })}
            />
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
                  The answer and rubric above move to the first part.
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
