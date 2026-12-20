import { useId, useState } from 'react';
import { useCourseChecks } from '@/hooks/use-course-checks';
import { errorMessage } from '@/lib/error-message';
import { ErrorAlert } from './error-alert';
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from './ui/alert-dialog';
import { Button } from './ui/button';
import { Checkbox } from './ui/checkbox';
import { Label } from './ui/label';

/** Ask whether GraderCraft should find the answer areas or the teacher draws them. */
export function AnswerAreaChoice({
  open,
  onOpenChange,
  onFind,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onFind: () => Promise<void>;
}) {
  const { admin, update } = useCourseChecks();
  const [remember, setRemember] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const rememberId = useId();

  async function choose(choice: 'find' | 'draw') {
    setBusy(true);
    setError('');
    try {
      if (admin && remember) await update.mutateAsync({ answer_areas: choice });
      if (choice === 'find') await onFind();
      onOpenChange(false);
    } catch (cause) {
      setError(errorMessage(cause, 'Could not do that. Try again.'));
    } finally {
      setBusy(false);
    }
  }

  return (
    <AlertDialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next);
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>
            How should GraderCraft find the answer areas?
          </AlertDialogTitle>
          <AlertDialogDescription>
            Find them for me: GraderCraft reads the template and draws a box for
            each answer. You can check them after. I'll draw them myself: you
            draw each box on the template.
          </AlertDialogDescription>
        </AlertDialogHeader>
        {admin && (
          <div className="flex items-center gap-2">
            <Checkbox
              id={rememberId}
              checked={remember}
              disabled={busy}
              onCheckedChange={setRemember}
            />
            <Label htmlFor={rememberId} className="text-sm">
              Remember my choice for this course
            </Label>
          </div>
        )}
        {error && <ErrorAlert error={error} />}
        <AlertDialogFooter>
          <Button
            type="button"
            variant="outline"
            disabled={busy}
            onClick={() => void choose('draw')}
          >
            I'll draw them myself
          </Button>
          <Button
            type="button"
            disabled={busy}
            onClick={() => void choose('find')}
          >
            Find them for me
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
