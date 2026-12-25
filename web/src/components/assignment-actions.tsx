/**
 * The "More" menu of an assignment's Answers & rubric page, and the question
 * asked before an assignment is deleted.
 */
import { errorMessage } from '@/lib/error-message';
import { useRef, useState } from 'react';
import { useRouter } from '@tanstack/react-router';
import { useCanDeleteAssignment } from '@/hooks/use-can-delete-assignment';
import {
  assignmentSummariesQuery,
  assignmentsQuery,
  deleteAssignment,
  type Assignment,
} from '@/api/queries';
import { ErrorAlert } from '@/components/error-alert';
import { useDownloadFolder } from './download-folder';
import { ChevronDown } from 'lucide-react';
import { Button } from './ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from './ui/dropdown-menu';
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

export function AssignmentActions({
  assignment,
  disabled,
  unsaved = false,
  items = [],
  onReplace,
  onDeleted,
}: {
  assignment: Assignment;
  disabled: boolean;
  /** Whether the page has changes that are not saved. */
  unsaved?: boolean;
  /** The page's own actions, listed first. */
  items?: { label: string; disabled?: boolean; onSelect: () => void }[];
  onReplace?: () => void;
  onDeleted: () => void;
}) {
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const canDelete = useCanDeleteAssignment();
  const download = useDownloadFolder(assignment, unsaved);

  // A grader with nothing else to choose from gets no menu at all.
  if (!canDelete && !onReplace && !items.length) return null;

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger
          ref={triggerRef}
          disabled={busy || disabled}
          render={<Button type="button" variant="outline" />}
        >
          {busy ? 'Deleting…' : 'More'} <ChevronDown aria-hidden="true" />
        </DropdownMenuTrigger>
        <DropdownMenuContent
          align="end"
          className="w-56"
          finalFocus={confirmOpen ? false : undefined}
        >
          {items.map((item) => (
            <DropdownMenuItem
              key={item.label}
              disabled={item.disabled}
              onClick={item.onSelect}
            >
              {item.label}
            </DropdownMenuItem>
          ))}
          {onReplace && (
            <DropdownMenuItem onClick={onReplace}>
              Replace answer key…
            </DropdownMenuItem>
          )}
          {canDelete && (items.length > 0 || onReplace) && (
            <DropdownMenuSeparator />
          )}
          {/* Instructors only, like deleting: the folder holds the answers. */}
          {canDelete && download.item}
          {canDelete && <DropdownMenuSeparator />}
          {canDelete && (
            <DropdownMenuItem
              variant="destructive"
              onClick={() => setConfirmOpen(true)}
            >
              Delete assignment…
            </DropdownMenuItem>
          )}
        </DropdownMenuContent>
      </DropdownMenu>
      {download.dialog}
      <DeleteAssignmentDialog
        assignment={assignment}
        open={confirmOpen}
        onOpenChange={setConfirmOpen}
        onBusyChange={setBusy}
        finalFocus={triggerRef}
        onDeleted={onDeleted}
        leaveTo="/assignments"
      />
    </>
  );
}

/** Asks before deleting an assignment, then deletes it and updates the
 * lists. Used by the assignment page's More menu and the Assignments list. */
export function DeleteAssignmentDialog({
  assignment,
  open,
  onOpenChange,
  onBusyChange,
  finalFocus,
  onDeleted,
  leaveTo,
}: {
  assignment: { id: string; title: string };
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onBusyChange?: (busy: boolean) => void;
  finalFocus?: React.RefObject<HTMLElement | null>;
  onDeleted?: () => void;
  /** Where to go once it is gone (the assignment's own page cannot stay). */
  leaveTo?: '/assignments';
}) {
  const router = useRouter();
  const pending = useRef(false);
  const [busy, setBusyState] = useState(false);
  const [error, setError] = useState('');
  const cancelRef = useRef<HTMLButtonElement>(null);
  const confirmOpen = open;
  const setConfirmOpen = onOpenChange;
  function setBusy(value: boolean) {
    setBusyState(value);
    onBusyChange?.(value);
  }

  async function remove() {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError('');
    try {
      await deleteAssignment(assignment.id);
    } catch (cause) {
      setError(errorMessage(cause, 'Could not delete assignment. Try again.'));
      pending.current = false;
      setBusy(false);
      return;
    }
    onDeleted?.();
    setConfirmOpen(false);
    pending.current = false;
    setBusy(false);
    try {
      const client = router.options.context.queryClient;
      await client.cancelQueries({ queryKey: assignmentsQuery.queryKey });
      client.setQueryData(assignmentsQuery.queryKey, (previous) =>
        (previous ?? []).filter((item) => item.id !== assignment.id)
      );
      client.setQueryData(assignmentSummariesQuery.queryKey, (previous) =>
        previous?.filter((item) => item.id !== assignment.id)
      );
      client.removeQueries({ queryKey: ['assignments', assignment.id] });
      if (leaveTo) await router.navigate({ to: leaveTo });
      await router.invalidate();
    } catch {
      setError('Assignment deleted. Return to the assignment list.');
    }
  }

  return (
    <AlertDialog
      open={confirmOpen}
      onOpenChange={(open) => {
        if (pending.current) return;
        if (!open) setError('');
        setConfirmOpen(open);
      }}
    >
      <AlertDialogContent initialFocus={cancelRef} finalFocus={finalFocus}>
        <AlertDialogHeader>
          <AlertDialogTitle>Delete assignment?</AlertDialogTitle>
          <AlertDialogDescription className="w-full min-w-0 text-pretty">
            <span className="inline-flex max-w-full min-w-0 align-bottom">
              <span className="shrink-0 whitespace-nowrap">
                This permanently deletes "
              </span>

              <span className="min-w-0 truncate" title={assignment.title}>
                {assignment.title}
              </span>

              <span className="shrink-0">"</span>
            </span>{' '}
            and all of its scans, submissions, grades, and QA files. Any copies
            made for your AI assistant are deleted too. Any running processing
            will stop after its current step. This cannot be undone.
          </AlertDialogDescription>
        </AlertDialogHeader>
        {error && (
          <ErrorAlert
            className="items-center [&>svg]:row-span-1 [&>svg]:translate-y-0"
            error={error}
          />
        )}
        <AlertDialogFooter>
          <AlertDialogCancel ref={cancelRef} disabled={busy}>
            Cancel
          </AlertDialogCancel>
          <AlertDialogAction
            type="button"
            variant="danger"
            disabled={busy}
            onClick={() => void remove()}
          >
            {busy ? 'Deleting…' : 'Delete assignment'}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
