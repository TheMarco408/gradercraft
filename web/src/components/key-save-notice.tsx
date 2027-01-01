import { useQueryClient } from '@tanstack/react-query';
import { RotateCcw, X } from 'lucide-react';
import { useState } from 'react';
import { updateAssignment } from '@/api/queries';
import { errorMessage } from '@/lib/error-message';
import { useKeySaves } from '@/stores/key-saves';
import { Button } from './ui/button';

/**
 * "Re-scored N graded answers · Undo" after an answer-key save changed saved
 * grades. No confirmation before the save: Undo puts the previous
 * key back the same way, and the grades follow it again.
 */
export function KeySaveNotice({
  assignmentId,
  blocked = false,
}: {
  assignmentId: string;
  /** There are unsaved changes, which Undo would replace. */
  blocked?: boolean;
}) {
  const last = useKeySaves((state) => state.last);
  const clear = useKeySaves((state) => state.clear);
  const markUndone = useKeySaves((state) => state.markUndone);
  const client = useQueryClient();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  if (!last || last.assignmentId !== assignmentId) return null;
  const save = last;

  async function undo() {
    setBusy(true);
    setError('');
    try {
      await updateAssignment(assignmentId, save.before, save.after, {
        remember: false,
      });
      markUndone();
    } catch (cause) {
      setError(
        errorMessage(
          cause,
          'Could not undo: the answer key changed since. Nothing was undone.'
        )
      );
    } finally {
      setBusy(false);
      await client
        .invalidateQueries({ queryKey: ['assignments', assignmentId] })
        .catch(() => undefined);
    }
  }

  return (
    <div
      role="status"
      className="mb-4 flex flex-wrap items-center gap-2 border bg-muted/40 p-2.5 text-sm"
    >
      <span>
        {save.imported
          ? `Saved. Imported answers into ${save.imported} question${save.imported === 1 ? '' : 's'}.`
          : save.added
            ? `Saved. Added the standard rubric to ${save.added} question${save.added === 1 ? '' : 's'}.`
            : 'Saved.'}
        {save.regraded > 0 &&
          ` Re-scored ${save.regraded} graded answer${save.regraded === 1 ? '' : 's'} to match the new answer key.`}
      </span>
      <Button
        type="button"
        variant="outline"
        size="sm"
        disabled={busy || blocked}
        title={blocked ? 'Save your changes first' : undefined}
        onClick={() => void undo()}
      >
        <RotateCcw aria-hidden="true" />
        Undo
      </Button>
      <Button
        type="button"
        variant="ghost"
        size="icon"
        aria-label="Dismiss"
        disabled={busy}
        onClick={clear}
      >
        <X aria-hidden="true" />
      </Button>
      {error && <p className="w-full text-destructive">{error}</p>}
    </div>
  );
}
