/**
 * The notice on the Outline page about the answer areas GraderCraft finds: it
 * shows progress, a failure, or asks a teacher to check the boxes. In the
 * page's full height it shrinks to one row so the template keeps the room.
 */
import { useId, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { cn } from 'cn';
import {
  ChevronDown,
  ChevronUp,
  CircleAlert,
  LoaderCircle,
} from 'lucide-react';
import { decideAreaCheck, type AssignmentOutline } from '@/api/outline';
import { useCourseChecks } from '@/hooks/use-course-checks';
import { errorMessage } from '@/lib/error-message';
import { startFindingAreas } from '@/lib/find-areas';
import { useOutlineFullHeight } from '@/stores/outline-full-height';
import { ErrorAlert } from './error-alert';
import { SteadyLabel } from './steady-label';
import { Alert, AlertDescription, AlertTitle } from './ui/alert';
import { Button } from './ui/button';
import { Checkbox } from './ui/checkbox';
import { Label } from './ui/label';

/** The one-row shape of the notice in full height; it wraps when narrow. */
const compactRow =
  'flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border bg-card px-3 py-1.5 text-sm';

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
  const detailsId = useId();
  // Only the compact row has a part that opens.
  const [open, setOpen] = useState(false);
  // Read here so that switching keeps this component, with the ticked box and
  // any request still running.
  const compact = useOutlineFullHeight((state) => state.fullHeight);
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

  if (check.status === 'finding' && compact)
    return (
      <div role="status" className={compactRow}>
        <LoaderCircle
          aria-hidden="true"
          className="size-4 motion-safe:animate-spin"
        />
        <p className="font-medium">Finding the answer areas…</p>
        <p className="text-xs text-muted-foreground">
          This can take a minute. You can leave this page.
        </p>
      </div>
    );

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
  const canRemember = admin && checks?.check_answer_areas === 'ask';
  const things = check.reasons.length;
  const size = compact ? 'sm' : 'default';

  const reasons = flagged && (
    <div>
      <p className="font-medium text-foreground">GraderCraft flagged:</p>
      <ul className="mt-1 list-disc pl-5">
        {check.reasons.map((reason) => (
          <li key={reason}>{reason}</li>
        ))}
      </ul>
    </div>
  );
  const rememberChoice = canRemember && (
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
  );
  // A flagged check has to be looked at, so it can be confirmed but not skipped.
  const decisions = (
    <>
      <Button
        type="button"
        size={size}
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
        size={size}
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
    </>
  );
  const cannotSkip = flagged && (
    <span className="text-xs">
      Checking can't be skipped while GraderCraft has flagged something.
    </span>
  );

  if (compact) {
    const Chevron = open ? ChevronUp : ChevronDown;
    return (
      <div role="alert" className="shrink-0 border bg-card text-sm">
        <div className={cn(compactRow, 'border-0')}>
          <CircleAlert aria-hidden="true" className="size-4" />
          <p className="font-medium">Check the answer areas</p>
          {/* The basis makes the row wrap before this is squeezed to a word
              per line. */}
          <p className="min-w-0 flex-1 basis-32 text-xs text-muted-foreground">
            Adjust any box that is off, then confirm.
          </p>
          {(flagged || canRemember) && (
            <Button
              type="button"
              size="sm"
              variant="ghost"
              aria-expanded={open}
              aria-controls={detailsId}
              onClick={() => setOpen(!open)}
            >
              {flagged
                ? `${things} ${things === 1 ? 'thing' : 'things'} to look at`
                : 'Options'}
              <Chevron aria-hidden="true" />
            </Button>
          )}
          {decisions}
        </div>
        {open && (flagged || canRemember) && (
          // Scrolls on its own, so a long list cannot push the template away.
          <div
            id={detailsId}
            className="grid max-h-40 gap-2 overflow-y-auto border-t px-3 py-2 text-xs text-muted-foreground"
          >
            {reasons}
            {cannotSkip}
            {rememberChoice}
          </div>
        )}
        {error && <ErrorAlert error={error} />}
      </div>
    );
  }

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
        {reasons}
        {error && <ErrorAlert error={error} />}
        {rememberChoice}
        <div className="flex flex-wrap items-center gap-2">
          {decisions}
          {cannotSkip}
        </div>
      </AlertDescription>
    </Alert>
  );
}
