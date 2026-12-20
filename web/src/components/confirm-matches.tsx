import { useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Check, LoaderCircle } from 'lucide-react';
import { submissionsQuery, type Submission } from '@/api/queries';
import { setStudent } from '@/api/roster';
import { Button } from '@/components/ui/button';
import { errorMessage } from '@/lib/error-message';

/** Confirms the students shown for these papers, one paper after the other.
 * Each request names the student on the screen, so a paper that changed
 * meanwhile is never confirmed as someone nobody saw. */
export function ConfirmMatches({
  assignmentId,
  submissions,
  label,
  className,
  onConfirm,
}: {
  assignmentId: string;
  submissions: Submission[];
  label: string;
  className?: string;
  onConfirm?: () => void;
}) {
  const client = useQueryClient();
  const [left, setLeft] = useState(0);
  const [error, setError] = useState('');

  async function confirm() {
    setError('');
    onConfirm?.();
    try {
      for (const [index, submission] of submissions.entries()) {
        setLeft(submissions.length - index);
        const updated = await setStudent(assignmentId, submission.id, {
          student_name: submission.student_name,
          student_id: submission.student_id,
        });
        client.setQueryData(
          submissionsQuery(assignmentId).queryKey,
          (previous) =>
            previous?.map((item) => (item.id === updated.id ? updated : item))
        );
      }
    } catch (cause) {
      setError(errorMessage(cause, 'Could not confirm. Try again.'));
    } finally {
      setLeft(0);
      void client.invalidateQueries({
        queryKey: ['assignments', assignmentId, 'canvas', 'grades'],
      });
    }
  }

  return (
    <>
      <Button
        variant="outline"
        size="sm"
        className={className}
        disabled={left > 0}
        onClick={() => void confirm()}
      >
        {left > 0 ? (
          <LoaderCircle
            className="motion-safe:animate-spin"
            aria-hidden="true"
          />
        ) : (
          <Check aria-hidden="true" />
        )}
        {left > 1 ? `Confirming, ${left} left…` : label}
      </Button>
      {error && (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      )}
    </>
  );
}
