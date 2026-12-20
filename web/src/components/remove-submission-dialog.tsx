import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Trash2 } from 'lucide-react';
import {
  removalInfoQuery,
  removalInvalidations,
  removeSubmission,
  type RemovalInfo,
} from '@/api/submission-removal';
import { ErrorAlert } from '@/components/error-alert';
import { SteadyLabel } from '@/components/steady-label';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';

const plural = (count: number, one: string, many: string) =>
  `${count} ${count === 1 ? one : many}`;

/** What goes with a submission, in plain words. */
export function removalFacts(info: RemovalInfo) {
  const facts = [
    info.answers === 0
      ? 'It has no answers.'
      : `${info.graded} of ${plural(info.answers, 'answer is', 'answers are')} graded.${info.graded > 0 ? ' Undo brings the grades back.' : ''}`,
  ];
  if (info.open_regrades > 0)
    facts.push(
      `${plural(info.open_regrades, 'regrade request is', 'regrade requests are')} still open. They go with it.`
    );
  facts.push(
    info.sent_to_canvas
      ? 'Its grade was already sent to Canvas. Removing it does not change Canvas.'
      : 'Its grade was not sent to Canvas.'
  );
  return facts;
}

export function RemoveSubmissionDialog({
  assignmentId,
  submissionId,
  label,
}: {
  assignmentId: string;
  submissionId: number;
  /** Who it is, for the title and the button's name. */
  label: string;
}) {
  const client = useQueryClient();
  const [open, setOpen] = useState(false);
  const info = useQuery({
    ...removalInfoQuery(assignmentId, submissionId),
    enabled: open,
  });
  const remove = useMutation({
    mutationFn: () => removeSubmission(assignmentId, submissionId),
    onSuccess: async () => {
      setOpen(false);
      await Promise.all(
        removalInvalidations(assignmentId).map((queryKey) =>
          client.invalidateQueries({ queryKey })
        )
      );
    },
  });
  return (
    <AlertDialog
      open={open}
      onOpenChange={(next, details) => {
        if (remove.isPending) return details.cancel();
        if (next) remove.reset();
        setOpen(next);
      }}
    >
      <AlertDialogTrigger
        render={
          <Button
            variant="ghost"
            aria-label={`Remove submission ${submissionId}`}
          />
        }
      >
        <Trash2 aria-hidden="true" />
        Remove
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle className="wrap-anywhere">
            Remove {label}?
          </AlertDialogTitle>
          <AlertDialogDescription>
            {info.data?.from_scan === false
              ? 'It leaves the assignment. It did not come from a scan, so no pages go back.'
              : 'It leaves the assignment. Its pages go back to the scan, where you can move them to another paper, create the submission again, or leave them out. The scan PDF does not change.'}
          </AlertDialogDescription>
        </AlertDialogHeader>
        {info.isError && <ErrorAlert error={info.error} />}
        {info.data && (
          <ul className="grid list-disc gap-1 ps-5 text-sm">
            {removalFacts(info.data).map((fact) => (
              <li key={fact}>{fact}</li>
            ))}
          </ul>
        )}
        {remove.isError && <ErrorAlert error={remove.error} />}
        <AlertDialogFooter>
          <AlertDialogCancel disabled={remove.isPending}>
            Cancel
          </AlertDialogCancel>
          <AlertDialogAction
            variant="danger"
            disabled={!info.data || remove.isPending}
            onClick={(event) => {
              event.preventDefault();
              remove.mutate();
            }}
          >
            <SteadyLabel
              busy={remove.isPending}
              idle="Remove submission"
              working="Removing…"
            />
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
