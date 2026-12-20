import { useEffect, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ScanText, X } from 'lucide-react';
import {
  cancelReadAnswers,
  dismissReadAnswers,
  planReadAnswers,
  readAnswersJobQuery,
  readingActive,
  startReadAnswers,
  type ReadJob,
  type ReadPlan,
} from '@/api/read-answers';
import { errorMessage } from '@/lib/error-message';
import { Button } from './ui/button';
import { needsSetup, SetupLink } from './setup-link';
import { AssistantLink, HandwritingAiOff } from './handwriting-ai-off';
import { useHandwritingAi } from '@/lib/handwriting-ai';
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

function readJobSummary(job: ReadJob) {
  if (job.status === 'starting')
    return job.reader === 'ai' ? 'Starting the AI…' : 'Starting Tesseract…';
  if (job.status === 'cancelling')
    return 'Cancelling after the current answer…';
  if (job.status === 'failed') return job.message;
  if (job.status === 'running')
    return `Reading answers: ${Math.min(job.done + 1, job.total)} of ${job.total}`;
  const parts = [
    `${job.status === 'cancelled' ? 'Cancelled after reading' : 'Read'} ${plural(job.read, 'answer')}`,
  ];
  if (job.unreadable) parts.push(`${job.unreadable} couldn’t be read`);
  if (job.skipped) parts.push(`${job.skipped} skipped (changed meanwhile)`);
  return parts.join(' · ');
}

/**
 * The web app's extraction step: read every answer image that has no text
 * yet with the built-in AI, so graders can search, group and draft from the
 * text. Handwriting is never read by Tesseract: without a capable
 * AI this shows why, and the answer picture stays for grading by eye.
 */
export function ReadAnswers({ assignmentId }: { assignmentId: string }) {
  const client = useQueryClient();
  const query = readAnswersJobQuery(assignmentId);
  const { data: job } = useQuery(query);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [plan, setPlan] = useState<ReadPlan | null>(null);
  const handwriting = useHandwritingAi();

  const finished = job && !readingActive(job);
  useEffect(() => {
    // New text shows on the grade page through events; lists refetch here.
    if (finished)
      void client.invalidateQueries({
        queryKey: ['assignments', assignmentId],
      });
  }, [finished, client, assignmentId]);

  async function attempt(action: () => Promise<void>) {
    setBusy(true);
    setError('');
    try {
      await action();
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setBusy(false);
    }
  }

  async function open() {
    const next = await planReadAnswers(assignmentId);
    if (next.unread === 0) {
      setError('Every answer already has text.');
      return;
    }
    setPlan(next);
  }

  async function start() {
    const job = await startReadAnswers(
      assignmentId,
      'ai',
      Boolean(plan?.confirm)
    );
    setPlan(null);
    client.setQueryData(query.queryKey, job);
  }

  const text = error || (job && readJobSummary(job));
  const failed = Boolean(error) || job?.status === 'failed';
  const usable = plan && plan.handwriting_ai && !plan.ai_problem;
  const unavailable = !handwriting.available && !readingActive(job);

  return (
    <div className="flex max-w-full flex-wrap items-center justify-end gap-x-3 gap-y-1 text-sm">
      {text && (
        <p
          role={failed ? 'alert' : 'status'}
          className={`min-w-0 wrap-anywhere ${failed ? 'text-destructive' : 'text-muted-foreground'}`}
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
      {unavailable ? (
        <HandwritingAiOff
          assignmentId={assignmentId}
          reason={handwriting.reason}
        />
      ) : readingActive(job) ? (
        <Button
          variant="outline"
          disabled={busy || job?.status === 'cancelling'}
          onClick={() =>
            void attempt(async () => {
              await cancelReadAnswers(assignmentId);
              await client.invalidateQueries({ queryKey: query.queryKey });
            })
          }
        >
          {job?.status === 'cancelling' ? 'Cancelling…' : 'Cancel reading'}
        </Button>
      ) : (
        <>
          {job && (
            <Button
              variant="ghost"
              className="size-11"
              aria-label="Dismiss reading results"
              title="Dismiss"
              disabled={busy}
              onClick={() =>
                void attempt(async () => {
                  await dismissReadAnswers(assignmentId);
                  client.setQueryData(query.queryKey, null);
                })
              }
            >
              <X aria-hidden="true" />
            </Button>
          )}
          <AssistantLink assignmentId={assignmentId} />
          <Button
            variant="outline"
            disabled={busy}
            onClick={() => void attempt(open)}
          >
            <ScanText aria-hidden="true" />
            Read answers
          </Button>
        </>
      )}
      <AlertDialog
        open={plan !== null}
        onOpenChange={(next) => !next && setPlan(null)}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Read answers into text?</AlertDialogTitle>
            <AlertDialogDescription>
              {plan &&
                `${plural(plan.unread, 'answer')} from ${plural(plan.students, 'student')} ${plan.unread === 1 ? 'has' : 'have'} no text yet. Reading them lets you search the answers and draft grades from them. Text you already have is kept.`}
            </AlertDialogDescription>
          </AlertDialogHeader>
          {plan && (
            <div className="space-y-2 text-sm">
              <p>
                <AssistantLink assignmentId={assignmentId}>
                  Ask your AI assistant
                </AssistantLink>{' '}
                to read them instead: it works on a copy with names and IDs
                painted out.
              </p>
              <div className="rounded-md border p-3">
                <p className="font-medium">
                  {plan.ai_provider
                    ? `${handwriting.kind === 'local' ? 'Local model' : 'Built-in AI'}: ${plan.ai_provider}`
                    : 'Built-in AI'}
                </p>
                <p className="text-muted-foreground">
                  {plan.ai_problem ??
                    (handwriting.kind === 'local'
                      ? 'Free and private, but weaker for handwriting.'
                      : 'One click, fastest. Reads handwriting and math; pay per use.')}
                  {plan.ai_problem && (
                    <>
                      {' '}
                      <SetupLink />
                    </>
                  )}
                </p>
              </div>
              {plan.confirm && (
                <p className="rounded-md bg-muted p-3 text-sm whitespace-pre-wrap">
                  {plan.confirm}
                </p>
              )}
            </div>
          )}
          <AlertDialogFooter>
            <AlertDialogCancel disabled={busy}>Cancel</AlertDialogCancel>
            <AlertDialogAction
              disabled={busy || !usable}
              onClick={() => void attempt(start)}
            >
              {plan?.confirm ? 'Send and read' : 'Read answers'}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
