import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { deleteAllCopies, leftoversQuery } from '@/api/assistant';
import { ErrorAlert } from '@/components/error-alert';
import { Alert, AlertDescription } from '@/components/ui/alert';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { formatSize } from '@/lib/format-size';

/**
 * Once every answer of the assignment is graded, offer to delete the copies
 * left for the AI assistant: there is no "finalize" step, so this
 * is where the space comes back. Shows nothing otherwise, or on any error.
 */
export function GradingDoneCopies({
  assignmentId,
  className,
}: {
  assignmentId: string;
  className?: string;
}) {
  const queryClient = useQueryClient();
  const { data } = useQuery(leftoversQuery(assignmentId));
  const [confirming, setConfirming] = useState(false);
  const [done, setDone] = useState<string | null>(null);
  const remove = useMutation({
    mutationFn: () => deleteAllCopies(assignmentId),
    onSuccess: async (result) => {
      setConfirming(false);
      setDone(
        `Deleted ${result.deleted} ${result.deleted === 1 ? 'copy' : 'copies'} (freed ${formatSize(result.freed_bytes)}).`
      );
      await queryClient.invalidateQueries({
        queryKey: ['assignments', assignmentId, 'assistant'],
      });
    },
  });

  if (done) {
    return (
      <p role="status" className={`text-sm ${className ?? ''}`}>
        {done}
      </p>
    );
  }
  if (!data?.all_graded || data.copies === 0) return null;
  const copies = `${data.copies} ${data.copies === 1 ? 'copy' : 'copies'}`;
  return (
    <>
      <Alert role="status" className={className}>
        <AlertDescription className="flex flex-wrap items-center gap-2">
          <span>
            Grading is done. {copies} for your assistant{' '}
            {data.copies === 1 ? 'is' : 'are'} left (
            {formatSize(data.size_bytes)}).
          </span>
          <Button
            size="sm"
            variant="outline"
            onClick={() => setConfirming(true)}
          >
            Delete {data.copies === 1 ? 'it' : 'them'}
          </Button>
        </AlertDescription>
      </Alert>
      {remove.isError && (
        <ErrorAlert title="The copies were not deleted." error={remove.error} />
      )}
      <AlertDialog open={confirming} onOpenChange={setConfirming}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              Delete the assistant&apos;s copies?
            </AlertDialogTitle>
            <AlertDialogDescription>
              This deletes {copies} ({formatSize(data.size_bytes)}). Every
              answer is graded, but results in a copy that were not merged are
              lost.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={remove.isPending}>
              Keep them
            </AlertDialogCancel>
            <AlertDialogAction
              variant="danger"
              disabled={remove.isPending}
              onClick={(event) => {
                event.preventDefault();
                remove.mutate();
              }}
            >
              Delete {copies}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
