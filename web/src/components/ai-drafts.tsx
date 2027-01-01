/**
 * AI draft grades on the Grade page: starting them from the Tools menu, what
 * the AI is doing now, and the state of the open question.
 */
import { questionNumber } from '@/lib/question-number';
import { useQuery } from '@tanstack/react-query';
import { X } from 'lucide-react';
import {
  aiDraftJobQuery,
  type DraftJob,
  type QuestionRun,
} from '@/api/queries';
import type { AiDrafting } from '@/hooks/use-ai-drafts';
import { needsSetup, SetupLink } from './setup-link';
import { AssistantLink, HandwritingAiOff } from './handwriting-ai-off';
import { useHandwritingAi } from '@/lib/handwriting-ai';
import { Button } from './ui/button';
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

function plural(count: number, noun: string) {
  return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

function active(job: DraftJob | null | undefined) {
  return (
    job?.status === 'starting' ||
    job?.status === 'running' ||
    job?.status === 'cancelling'
  );
}

function working(run: QuestionRun) {
  return run.status === 'reading' || run.status === 'drafting';
}

function total(job: DraftJob, key: 'drafted' | 'low_confidence') {
  return job.questions.reduce((sum, run) => sum + run[key], 0);
}

function jobSummary(job: DraftJob) {
  if (job.status === 'starting') return 'Starting the AI…';
  if (job.status === 'cancelling')
    return 'Cancelling AI after the current request…';
  if (job.status === 'failed') return job.message;
  if (job.status === 'running') {
    const queued = job.questions.filter((run) => run.status !== 'skipped');
    const current = queued.findIndex(working);
    return current < 0
      ? 'AI is drafting grades…'
      : `AI is on Question ${questionNumber(queued[current].question_id)} (${current + 1} of ${queued.length})`;
  }
  const parts = [
    `${job.status === 'cancelled' ? 'Cancelled after drafting' : 'AI drafted'} ${plural(total(job, 'drafted'), 'grade')}`,
  ];
  const low = total(job, 'low_confidence');
  if (low) parts.push(`${low} left for you`);
  return parts.join(' · ');
}

/** What the AI is doing or did, with Cancel or Dismiss. It stays outside the
 * menu, because nobody should have to look for it; it is empty without a run. */
export function AiDraftStatus({ drafting }: { drafting: AiDrafting }) {
  const { job, busy, error, confirm } = drafting;
  const text =
    error || (job ? jobSummary(job) : busy ? 'Starting the AI…' : null);
  const failed = Boolean(error) || job?.status === 'failed';
  return (
    <>
      {text && (
        <p
          role={failed ? 'alert' : 'status'}
          className={`min-w-0 text-sm wrap-anywhere ${failed ? 'text-destructive' : 'text-muted-foreground'}`}
        >
          {text}
          {failed && needsSetup(text) && (
            <>
              {' '}
              <SetupLink />
            </>
          )}
        </p>
      )}
      {active(job) ? (
        <Button
          variant="outline"
          disabled={busy || job?.status === 'cancelling'}
          onClick={() => void drafting.cancel()}
        >
          {job?.status === 'cancelling' ? 'Cancelling AI…' : 'Cancel AI'}
        </Button>
      ) : (
        job && (
          <Button
            variant="ghost"
            className="size-11"
            aria-label="Dismiss AI results"
            title="Dismiss"
            disabled={busy}
            onClick={() => void drafting.dismiss()}
          >
            <X aria-hidden="true" />
          </Button>
        )
      )}
      <AlertDialog
        open={confirm !== null}
        onOpenChange={(open) => !open && drafting.decline()}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Send answers to a cloud AI?</AlertDialogTitle>
            <AlertDialogDescription className="whitespace-pre-wrap">
              {confirm}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={busy}>Don’t send</AlertDialogCancel>
            <AlertDialogAction
              disabled={busy}
              onClick={() => void drafting.accept()}
            >
              Send and draft
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

/** The ways to start AI drafting, one per line, for the Tools menu. */
export function AiDraftActions({
  assignmentId,
  drafting,
  onStart,
}: {
  assignmentId: string;
  drafting: AiDrafting;
  /** Called when drafting is asked for, so that the menu can close. */
  onStart: () => void;
}) {
  const handwriting = useHandwritingAi();
  if (active(drafting.job))
    return (
      <p className="px-2 py-1 text-sm text-muted-foreground">
        The AI is drafting grades.
      </p>
    );
  if (!handwriting.available)
    return (
      <div className="px-2 py-1 text-sm">
        <HandwritingAiOff
          assignmentId={assignmentId}
          reason={handwriting.reason}
        />
      </div>
    );
  return (
    <>
      <div className="flex min-h-10 items-center px-2 text-sm">
        <AssistantLink assignmentId={assignmentId} />
      </div>
      <Button
        variant="ghost"
        className="w-full justify-start px-2"
        disabled={drafting.busy}
        onClick={() => {
          onStart();
          void drafting.draft();
        }}
      >
        Draft grades with built-in AI
      </Button>
    </>
  );
}

function questionSummary(run: QuestionRun, job: DraftJob) {
  switch (run.status) {
    case 'queued': {
      const current = job.questions.find(working);
      return current
        ? `Waiting for the AI to finish Question ${questionNumber(current.question_id)}.`
        : 'Waiting for the AI.';
    }
    case 'reading':
      return `AI is reading answers: ${Math.min(run.done + 1, run.total)} of ${run.total}`;
    case 'drafting':
      return `AI is drafting grades: ${Math.min(run.done + 1, run.total)} of ${run.total}`;
    case 'skipped':
      return 'AI skipped this question because it has no rubric.';
    case 'stopped':
      return 'AI stopped before finishing this question.';
    case 'done': {
      const parts = [];
      if (run.read) parts.push(`Read ${plural(run.read, 'answer')}`);
      parts.push(`AI drafted ${plural(run.drafted, 'grade')}`);
      if (run.low_confidence)
        parts.push(`${run.low_confidence} left for you (low confidence)`);
      if (run.unreadable) parts.push(`${run.unreadable} couldn’t be read`);
      if (run.errors) parts.push(`${run.errors} failed`);
      if (run.skipped) parts.push(`${run.skipped} skipped (changed meanwhile)`);
      return parts.join(' · ');
    }
  }
}

export function QuestionAiStatus({
  assignmentId,
  questionId,
}: {
  assignmentId: string;
  questionId: string;
}) {
  const { data: job } = useQuery(aiDraftJobQuery(assignmentId));
  const run = job?.questions.find((item) => item.question_id === questionId);
  if (!job || !run) return null;
  return (
    <p role="status" className="text-sm wrap-anywhere text-muted-foreground">
      {questionSummary(run, job)}
    </p>
  );
}
