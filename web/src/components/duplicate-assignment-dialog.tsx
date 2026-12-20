import { useId, useRef, useState, type FormEvent, type RefObject } from 'react';
import { useQuery } from '@tanstack/react-query';
import { useRouter } from '@tanstack/react-router';
import { authQuery, isInstructor } from '@/api/auth';
import { copyTitle, duplicateAssignment } from '@/api/assignment-duplicate';
import { assignmentSummariesQuery } from '@/api/queries';
import { errorMessage } from '@/lib/error-message';
import { ErrorAlert } from '@/components/error-alert';
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { Field, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';

/** Whether this person may copy an assignment: instructors only. */
export function useCanDuplicate() {
  return isInstructor(useQuery(authQuery).data);
}

/** Names the copy, makes it, and opens its Answers & rubric page. */
export function DuplicateAssignmentDialog({
  assignment,
  open,
  onOpenChange,
  finalFocus,
}: {
  assignment: { id: string; title: string };
  open: boolean;
  onOpenChange: (open: boolean) => void;
  finalFocus?: RefObject<HTMLElement | null>;
}) {
  const router = useRouter();
  const inputId = useId();
  const pending = useRef(false);
  const [title, setTitle] = useState(copyTitle(assignment.title));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (pending.current) return;
    if (!title.trim()) {
      setError('Enter an assignment name.');
      return;
    }
    pending.current = true;
    setBusy(true);
    setError('');
    try {
      const copy = await duplicateAssignment(assignment.id, title);
      const client = router.options.context.queryClient;
      await client.invalidateQueries({ queryKey: ['assignments'] });
      await client.invalidateQueries({ queryKey: ['assignment-summaries'] });
      onOpenChange(false);
      await router.navigate({
        to: '/assignments/$assignmentId',
        params: { assignmentId: copy.id },
      });
    } catch (cause) {
      setError(errorMessage(cause, 'Could not duplicate the assignment.'));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  return (
    <AlertDialog
      open={open}
      onOpenChange={(next) => {
        if (pending.current) return;
        if (next) {
          setTitle(copyTitle(assignment.title));
          setError('');
        }
        onOpenChange(next);
      }}
    >
      <AlertDialogContent finalFocus={finalFocus}>
        <form onSubmit={(event) => void submit(event)} className="grid gap-4">
          <AlertDialogHeader>
            <AlertDialogTitle>Duplicate as new assignment</AlertDialogTitle>
            <AlertDialogDescription>
              Copies the answer key, rubrics, pictures, style, scan settings and
              template with its answer areas. Scans, submissions and grades stay
              with the original.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <Field>
            <FieldLabel htmlFor={inputId}>
              Name of the new assignment
            </FieldLabel>
            <Input
              id={inputId}
              value={title}
              maxLength={200}
              autoComplete="off"
              onChange={(event) => setTitle(event.target.value)}
              onFocus={(event) => event.currentTarget.select()}
              autoFocus
            />
          </Field>
          {error && <ErrorAlert error={error} />}
          <AlertDialogFooter>
            <AlertDialogCancel disabled={busy}>Cancel</AlertDialogCancel>
            <Button type="submit" disabled={busy}>
              {busy ? 'Duplicating…' : 'Duplicate assignment'}
            </Button>
          </AlertDialogFooter>
        </form>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/** The Answers & rubric page's link: shown to instructors once the assignment
 * has submissions, because a copy is how a graded assignment gets improved. */
export function DuplicateAssignmentButton({
  assignmentId,
}: {
  assignmentId: string;
}) {
  const canDuplicate = useCanDuplicate();
  const summary = useQuery(assignmentSummariesQuery).data?.find(
    (item) => item.id === assignmentId
  );
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  if (!canDuplicate || !summary || summary.submission_count === 0) return null;
  return (
    <>
      <Button
        ref={triggerRef}
        type="button"
        variant="outline"
        data-tone="violet"
        onClick={() => setOpen(true)}
      >
        Duplicate as new assignment
      </Button>
      <DuplicateAssignmentDialog
        assignment={summary}
        open={open}
        onOpenChange={setOpen}
        finalFocus={triggerRef}
      />
    </>
  );
}
