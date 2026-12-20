import { useId, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { CircleAlert, LoaderCircle } from 'lucide-react';
import { decideAreaCheck, type AssignmentOutline } from '@/api/outline';
import { useCourseChecks } from '@/hooks/use-course-checks';
import { errorMessage } from '@/lib/error-message';
import { startFindingAreas } from '@/lib/find-areas';
import { ErrorAlert } from './error-alert';
import { SteadyLabel } from './steady-label';
import { Alert, AlertDescription, AlertTitle } from './ui/alert';
import { Button } from './ui/button';
import { Checkbox } from './ui/checkbox';
import { Label } from './ui/label';

/** Where finding and checking this version's answer areas stands. */
export function AnswerAreaCheck({
  assignmentId,
  outline,
}: {
  assignmentId: string;
  outline: AssignmentOutline;
}) {
  const queryClient = useQueryClient();
  const { checks, admin, update } = useCourseChecks();
  const [remember, setRemember] = useState(false);
  const [busy, setBusy] = useState<'' | 'find' | 'confirm' | 'skip'>('');
  const [error, setError] = useState('');
  const rememberId = useId();
  const check = outline.area_check;
  if (!check) return null;
  const version = outline.version;

  async function run(action: typeof busy, work: () => Promise<unknown>) {
    setBusy(action);
    setError('');
    try {
      await work();
      await queryClient.invalidateQueries({
        queryKey: ['assignments', assignmentId, 'outline'],
      });
    } catch (cause) {
      setError(errorMessage(cause, 'Could not do that. Try again.'));
    } finally {
      setBusy('');
    }
  }

  function decide(decision: 'confirm' | 'skip') {
    void run(decision, async () => {
      await decideAreaCheck(assignmentId, version, decision);
      if (admin && remember)
        await update.mutateAsync({
          check_answer_areas:
            decision === 'confirm' ? 'always' : 'skip_when_clean',
        });
    });
  }

  if (check.status === 'finding')
    return (
      <Alert role="status">
        <LoaderCircle aria-hidden="true" className="motion-safe:animate-spin" />
        <AlertTitle>Finding the answer areas…</AlertTitle>
        <AlertDescription>
          This can take a minute. You can leave this page.
        </AlertDescription>
      </Alert>
    );

  if (check.status === 'failed')
    return (
      <ErrorAlert
        title="GraderCraft could not find the answer areas."
        error={error || check.error || 'Something went wrong. Try again.'}
      >
        <Button
          type="button"
          variant="outline"
          disabled={busy !== ''}
          onClick={() =>
            void run('find', () =>
              startFindingAreas(queryClient, assignmentId, version)
            )
          }
        >
          <SteadyLabel
            busy={busy === 'find'}
            idle="Try again"
            working="Starting…"
          />
        </Button>
        <p className="text-muted-foreground">
          You can also draw the boxes yourself.
        </p>
      </ErrorAlert>
    );

  if (check.status === 'skipped')
    return (
      <p className="text-sm text-muted-foreground" role="status">
        Answer areas were not checked.
      </p>
    );

  if (check.status !== 'unchecked') return null;

  const flagged = check.reasons.length > 0;
  return (
    <Alert>
      <CircleAlert aria-hidden="true" />
      <AlertTitle>Check the answer areas</AlertTitle>
      <AlertDescription className="grid gap-3">
        <p>
          GraderCraft found these boxes automatically. They may be wrong, and a
          wrong box crops that answer badly for every student. Look them over
          and adjust any that are off.
        </p>
        {flagged && (
          <div>
            <p className="font-medium text-foreground">GraderCraft flagged:</p>
            <ul className="mt-1 list-disc pl-5">
              {check.reasons.map((reason) => (
                <li key={reason}>{reason}</li>
              ))}
            </ul>
          </div>
        )}
        {error && <ErrorAlert error={error} />}
        {admin && checks?.check_answer_areas === 'ask' && (
          <div className="flex items-center gap-2">
            <Checkbox
              id={rememberId}
              checked={remember}
              disabled={busy !== ''}
              onCheckedChange={setRemember}
            />
            <Label htmlFor={rememberId} className="text-sm">
              Remember my choice for this course
            </Label>
          </div>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            disabled={busy !== ''}
            onClick={() => decide('confirm')}
          >
            <SteadyLabel
              busy={busy === 'confirm'}
              idle="Confirm areas"
              working="Confirming…"
            />
          </Button>
          <Button
            type="button"
            variant="outline"
            disabled={busy !== '' || flagged}
            onClick={() => decide('skip')}
          >
            <SteadyLabel
              busy={busy === 'skip'}
              idle="Skip checking"
              working="Skipping…"
            />
          </Button>
          {flagged && (
            <span className="text-xs">
              Checking can't be skipped while GraderCraft has flagged something.
            </span>
          )}
        </div>
      </AlertDescription>
    </Alert>
  );
}
