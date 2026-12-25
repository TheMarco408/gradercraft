/**
 * The grading side of the Grade page: the score, the rubric and the feedback
 * of one answer, saved as they change.
 */
import {
  Fragment,
  useEffect,
  useState,
  type ReactNode,
  type RefObject,
} from 'react';
import { useQuery } from '@tanstack/react-query';
import { ErrorAlert } from '@/components/error-alert';
import {
  Check,
  CircleAlert,
  CircleCheck,
  Contrast,
  Eraser,
  LoaderCircle,
  PenLine,
  Star,
  X,
} from 'lucide-react';
import { type Answer, type Question } from '@/api/queries';
import { parseAiDraft } from '@/lib/ai-draft';
import {
  criterionName,
  rubricItemCredit,
  scoreCredit,
  type Credit,
} from '@/lib/grading';
import { usePreferences } from '@/stores/preferences';
import {
  rubricEditorQuery,
  rubricEditorChanged,
  type RubricEditorDraft,
} from '@/lib/rubric-editor-draft';
import { useGradeEditor } from '@/hooks/use-grade-editor';
import { RubricEditSheet } from './rubric-edit-sheet';
import { useCanChangeKey } from '@/hooks/use-can-change-key';
import { GradingText } from './grading-text';
import { Button } from './ui/button';
import { Label } from './ui/label';
import { Kbd } from './ui/kbd';
import { Textarea } from './ui/textarea';
import { Input } from './ui/input';
import { GradeRecoveryDialog } from './grade-recovery-dialog';
import { useGradingShortcutHints } from '@/hooks/use-grading-hotkeys';
import { rubricActions } from '@/lib/grading-shortcuts';
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogCancel,
} from './ui/alert-dialog';

// Shown beside each rubric item's points in the Modern style, so color is not the only cue.
const creditIcons = {
  full: Check,
  partial: Contrast,
  none: X,
  bonus: Star,
} satisfies Record<Credit, unknown>;

const creditNames: Record<Credit, string> = {
  full: 'full credit',
  partial: 'partial credit',
  none: 'no credit',
  bonus: 'bonus',
};

/** `regrade` is the answer's regrade request, or nothing when the page shows
 * it elsewhere. `onNext` opens the next answer to grade, if one is left.
 * `advanceRef`, when given, is filled with this panel's save-and-next (or
 * Confirm & next), so a button elsewhere on the page can run it. */
export function GradePanel({
  assignmentId,
  question,
  answer,
  navigating,
  onNext,
  regrade,
  advanceRef,
}: {
  assignmentId: string;
  question: Question;
  answer: Answer;
  navigating: boolean;
  onNext: (() => void) | undefined;
  regrade: ReactNode;
  advanceRef?: RefObject<(() => void) | null>;
}) {
  const modern = usePreferences((state) => state.interfaceStyle === 'modern');
  const { data: rubricDraft } = useQuery<RubricEditorDraft>(
    rubricEditorQuery(assignmentId, question.id, answer.version ?? null)
  );
  const rubricStatus =
    rubricDraft?.generation.status === 'running'
      ? 'Drafting rubric with AI…'
      : rubricDraft?.generation.status === 'failed'
        ? 'AI rubric draft failed · Open Edit for details'
        : rubricDraft?.aiDraft
          ? 'AI rubric draft ready · Review and save'
          : rubricDraft && rubricEditorChanged(rubricDraft)
            ? 'Rubric changes not saved'
            : null;
  // Graders grade with the rubric they are given; changing it is for instructors.
  const canEditRubric = useCanChangeKey();
  const [editingRubric, setEditingRubric] = useState(false);
  const {
    saved,
    draft,
    recovered,
    recover,
    conflict,
    resolveConflict,
    dismissConflict,
    assignedTo,
    confirmAssigned,
    declineAssigned,
    persist,
    confirmDraft,
    confirming,
    confirmError,
    saving,
    feedback,
    scoreInput,
    message,
    error,
    dirty,
    validScore,
    score,
    busy,
    change,
    choose,
    clearScore,
    reload,
    requestReload,
    reloadOpen,
    setReloadOpen,
    blocker,
    discardAndLeave,
    retryAndLeave,
  } = useGradeEditor({
    assignmentId,
    question,
    answer,
    navigating,
    onNext,
    paused: editingRubric,
  });
  // An unsaved grade was chosen from the rubric about to change; let it land
  // first so the edit sees it (and can carry it along).
  const rubricLocked = busy || saving || dirty || Boolean(error);
  const { shortcut, shortcutAria } = useGradingShortcutHints();
  const aiDraft = parseAiDraft(saved.analysis);
  const unreviewed = aiDraft !== null && !aiDraft.reviewed;
  // Hand the page this answer's save-and-next; it is rebuilt every render,
  // so the page always runs the current one.
  useEffect(() => {
    if (!advanceRef) return;
    advanceRef.current = () => void persist(true);
    return () => {
      advanceRef.current = null;
    };
  });
  return (
    <section
      className="min-w-0"
      aria-labelledby="rubric-heading"
      aria-busy={saving}
    >
      {answer.page_changed && (
        <p
          role="status"
          className="mb-4 flex gap-2 border border-chart-4/40 bg-chart-4/10 p-2.5 text-sm"
        >
          <CircleAlert
            className="mt-0.5 size-4 shrink-0 text-chart-4"
            aria-hidden="true"
          />
          A page of this paper was moved after it was graded, and this answer
          was cut again. Check the grade; saving it clears this note.
        </p>
      )}
      {answer.key_changed && (
        <p
          role="status"
          className="mb-4 flex gap-2 border border-chart-4/40 bg-chart-4/10 p-2.5 text-sm"
        >
          <CircleAlert
            className="mt-0.5 size-4 shrink-0 text-chart-4"
            aria-hidden="true"
          />
          This question&apos;s points changed in the answer key after this score
          was typed. Check the score; saving it clears this note.
        </p>
      )}
      {regrade}
      <div className="mb-5 grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-1">
        <div className="flex min-w-0 flex-wrap items-baseline gap-x-3 gap-y-1">
          <h2 id="rubric-heading" className="font-semibold">
            Rubric
          </h2>
          {canEditRubric && (
            <Button
              variant="ghost"
              size="sm"
              className="-ms-1.5 self-center text-muted-foreground"
              disabled={rubricLocked}
              title={
                rubricLocked
                  ? 'Available once this grade has finished saving'
                  : 'Edit this question’s rubric in the answer key'
              }
              onClick={() => setEditingRubric(true)}
            >
              <PenLine aria-hidden="true" />
              Edit
              <span className="sr-only"> rubric</span>
            </Button>
          )}
          {rubricStatus && (
            <p role="status" className="text-sm text-muted-foreground">
              {rubricStatus}
            </p>
          )}
          <p
            role="status"
            className="flex min-w-0 items-center gap-1.5 text-sm wrap-anywhere text-muted-foreground"
          >
            {modern &&
              !error &&
              (saving || dirty ? (
                <LoaderCircle
                  className="size-3.5 shrink-0 motion-safe:animate-spin"
                  aria-hidden="true"
                />
              ) : saved.points_awarded !== null && !unreviewed ? (
                <CircleCheck
                  key={saved.points_awarded}
                  className="gc-appear size-3.5 shrink-0 text-success"
                  aria-hidden="true"
                />
              ) : null)}
            {error
              ? 'Not saved'
              : saving
                ? 'Saving…'
                : dirty
                  ? 'Saving…'
                  : unreviewed
                    ? `AI draft${aiDraft.confidence !== null ? ` · ${aiDraft.confidence}% confident` : ''}`
                    : message ||
                      (saved.points_awarded === null ? 'Not graded' : 'Saved')}
          </p>
          {unreviewed && (
            <Button
              size="sm"
              variant="outline"
              className="h-auto min-h-11 max-w-full whitespace-normal focus-visible:ring-2"
              disabled={rubricLocked || confirming}
              onClick={() => void confirmDraft()}
            >
              Confirm AI grade
            </Button>
          )}
        </div>
        <div className="flex items-center gap-1.5">
          <Label htmlFor="grade-score" className="sr-only">
            Score
          </Label>
          <Input
            ref={scoreInput}
            id="grade-score"
            type="number"
            min="0"
            step="any"
            placeholder="—"
            data-credit={
              modern
                ? (scoreCredit(
                    draft.manual
                      ? draft.score === '' || !validScore
                        ? null
                        : Number(draft.score)
                      : score,
                    question.possible_points
                  ) ?? undefined)
                : undefined
            }
            className="score-box field-sizing-content h-11 max-w-28 min-w-16 [appearance:textfield] text-end text-lg font-semibold tabular-nums md:text-lg [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
            value={draft.manual ? draft.score : (score?.toString() ?? '')}
            disabled={busy}
            title={
              shortcut('focusScore')
                ? `Focus score (${shortcut('focusScore')})`
                : undefined
            }
            aria-keyshortcuts={shortcutAria('focusScore')}
            aria-invalid={!validScore}
            aria-describedby={draft.manual ? 'score-hint' : undefined}
            onFocus={(event) => event.currentTarget.select()}
            onChange={(event) =>
              change({
                ...draft,
                labels: [],
                manual: true,
                score: event.target.value,
              })
            }
          />
          <span className="text-sm whitespace-nowrap text-muted-foreground tabular-nums">
            / {question.possible_points}
          </span>
          <Button
            variant="ghost"
            className="size-11"
            aria-label="Clear grade"
            title={
              shortcut('clearGrade')
                ? `Clear grade (${shortcut('clearGrade')})`
                : 'Clear grade'
            }
            disabled={busy || (score === null && !draft.manual)}
            aria-keyshortcuts={shortcutAria('clearGrade')}
            onClick={clearScore}
          >
            <Eraser aria-hidden="true" />
          </Button>
        </div>
        {modern && (
          <ScoreMeter
            score={
              draft.manual
                ? draft.score === '' || !validScore
                  ? null
                  : Number(draft.score)
                : score
            }
            possible={question.possible_points}
          />
        )}
        {draft.manual && (
          <p
            id="score-hint"
            className="col-span-2 text-xs text-muted-foreground"
          >
            Custom score. Select a rubric item to score by rubric instead.
          </p>
        )}
      </div>
      {confirmError && <ErrorAlert className="mb-4" error={confirmError} />}
      {recovered.length > 0 && (
        <div className="mb-4 grid gap-2">
          <p>
            Unsaved work from an earlier visit or another tab. Changing this
            grade discards it.
          </p>
          {recovered.map(({ key, value }, index) => (
            <Button
              key={key}
              variant="outline"
              disabled={busy || saving || dirty}
              onClick={() => recover(value)}
            >
              Recover draft {index + 1}
            </Button>
          ))}
        </div>
      )}
      <fieldset disabled={busy} className="grid min-w-0 gap-2">
        <legend className="sr-only">Rubric choices</legend>
        {question.rubric.map((option, index) => {
          const selected = !draft.manual && draft.labels.includes(option.label);
          const credit = rubricItemCredit(question, option);
          const CreditIcon = creditIcons[credit];
          // The first criterion of a group brings the group's heading.
          const heading =
            option.group && option.group !== question.rubric[index - 1]?.group
              ? option.group
              : null;
          return (
            <Fragment key={index}>
              {heading && (
                <p className="mt-2 flex flex-wrap items-baseline gap-x-2 text-sm">
                  <span className="font-medium wrap-anywhere">{heading}</span>
                  <span className="text-muted-foreground">
                    {option.pick_one ? 'Choose one' : 'Choose all that apply'}
                  </span>
                </p>
              )}
              <div
                data-credit={credit}
                data-selected={selected || undefined}
                data-draft={unreviewed || undefined}
                className={`credit-item border has-[>button:focus-visible]:border-ring has-[>button:focus-visible]:ring-1 has-[>button:focus-visible]:ring-ring/50 ${selected ? 'border-foreground bg-muted' : 'border-border'} ${selected && unreviewed ? 'border-dashed' : ''}`}
              >
                <Button
                  variant="ghost"
                  type="button"
                  aria-keyshortcuts={
                    rubricActions[index]
                      ? shortcutAria(rubricActions[index])
                      : undefined
                  }
                  aria-pressed={selected}
                  onClick={() => choose(index)}
                  className="block h-auto w-full px-3 py-2.5 text-start whitespace-normal focus-visible:border-transparent focus-visible:ring-0"
                >
                  <span className="flex items-start gap-3">
                    <span
                      className="credit-badge flex min-h-6 min-w-6 shrink-0 items-center justify-center border px-1 text-xs"
                      aria-hidden="true"
                    >
                      {selected ? (
                        <Check size={14} />
                      ) : rubricActions[index] ? (
                        shortcut(rubricActions[index])
                      ) : null}
                    </span>
                    <span className="min-w-0 flex-1 wrap-anywhere">
                      {option.group && (
                        <span className="sr-only">{option.group}: </span>
                      )}
                      {criterionName(option)}
                    </span>
                    <span className="credit-points shrink-0 tabular-nums">
                      <CreditIcon
                        className="credit-icon size-3.5"
                        aria-hidden="true"
                      />
                      {option.points_delta > 0 ? '+' : ''}
                      {option.points_delta}
                      {modern && (
                        <span className="sr-only">, {creditNames[credit]}</span>
                      )}
                    </span>
                  </span>
                </Button>
                {option.default_comment && (
                  <div className="px-3 pb-3 text-xs text-muted-foreground">
                    <GradingText>{option.default_comment}</GradingText>
                  </div>
                )}
              </div>
            </Fragment>
          );
        })}
        {!question.rubric.length && (
          <p className="text-muted-foreground">
            No rubric items. Enter a score below.
          </p>
        )}
      </fieldset>
      {draft.labels.some(
        (label) => !question.rubric.some((option) => option.label === label)
      ) && (
        <p className="mt-3 text-sm" role="alert">
          Some saved rubric items are no longer available. Choose a current item
          before saving.
        </p>
      )}
      <div className="mt-6 grid gap-2">
        <Label
          htmlFor="grading-feedback"
          className="text-base leading-normal font-medium"
        >
          Feedback{' '}
          {shortcut('focusFeedback') && <Kbd>{shortcut('focusFeedback')}</Kbd>}
        </Label>
        <Textarea
          ref={feedback}
          className="field-sizing-fixed resize-y text-base md:text-sm"
          id="grading-feedback"
          aria-keyshortcuts={shortcutAria('focusFeedback')}
          rows={3}
          value={draft.analysis}
          maxLength={50000}
          disabled={busy}
          placeholder="Explain the score or how to improve."
          onChange={(event) =>
            change({ ...draft, analysis: event.target.value })
          }
        />
      </div>
      {error && <ErrorAlert className="mt-2" error={error} />}
      {error && (
        <div className="mt-3 flex gap-2">
          <Button disabled={busy || saving} onClick={() => void persist()}>
            Retry save
          </Button>
          <Button
            variant="outline"
            disabled={busy || saving}
            onClick={requestReload}
          >
            Reload saved answer
          </Button>
        </div>
      )}
      <AlertDialog
        open={conflict !== null}
        onOpenChange={(open) => {
          if (!open && !saving) dismissConflict();
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>This answer changed</AlertDialogTitle>
            <AlertDialogDescription>
              Compare the saved answer with your changes before choosing which
              to keep.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <div className="grid gap-4 text-sm">
            <div>
              <p className="font-medium">
                Saved answer: {conflict?.points_awarded ?? 'Ungraded'}
              </p>
              <p>{conflict?.rubric_labels.join(', ')}</p>
              <p className="max-h-40 overflow-auto whitespace-pre-wrap">
                {conflict?.analysis}
              </p>
            </div>
            <div>
              <p className="font-medium">Your changes: {score ?? 'Ungraded'}</p>
              <p>{draft.labels.join(', ')}</p>
              <p className="max-h-40 overflow-auto whitespace-pre-wrap">
                {draft.analysis}
              </p>
            </div>
          </div>
          <AlertDialogFooter className="flex-wrap">
            <AlertDialogCancel disabled={saving}>
              Keep editing
            </AlertDialogCancel>
            <Button
              variant="outline"
              disabled={saving}
              onClick={() => void resolveConflict(false)}
            >
              Use saved answer
            </Button>
            <Button
              disabled={saving}
              onClick={() => void resolveConflict(true)}
            >
              Save my changes
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
      <AlertDialog
        open={assignedTo !== null}
        onOpenChange={(open) => {
          if (!open) declineAssigned();
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Assigned to someone else</AlertDialogTitle>
            <AlertDialogDescription>
              This question is assigned to {assignedTo}. Grade it anyway?
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Don’t grade it</AlertDialogCancel>
            <Button onClick={confirmAssigned}>Grade it anyway</Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
      <RubricEditSheet
        assignmentId={assignmentId}
        target={
          editingRubric && canEditRubric
            ? { questionId: question.id, version: answer.version }
            : null
        }
        onClose={() => setEditingRubric(false)}
      />
      <GradeRecoveryDialog
        mode={
          reloadOpen ? 'reload' : blocker.status === 'blocked' ? 'leave' : null
        }
        busy={busy || saving}
        onCancel={() => {
          setReloadOpen(false);
          blocker.reset?.();
        }}
        onDiscard={reloadOpen ? () => void reload() : discardAndLeave}
        onRetry={() => void retryAndLeave()}
      />
    </section>
  );
}

/** Points earned as a bar under the score, colored by credit (Modern style). */
function ScoreMeter({
  score,
  possible,
}: {
  score: number | null;
  possible: number;
}) {
  const credit = scoreCredit(score, possible);
  const share =
    score === null || possible <= 0
      ? 0
      : Math.max(0, Math.min(100, (score / possible) * 100));
  return (
    <div
      className="score-meter col-span-2"
      data-credit={credit ?? undefined}
      aria-hidden="true"
    >
      <span className="gc-meter-fill" style={{ width: `${share}%` }} />
    </div>
  );
}
