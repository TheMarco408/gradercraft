/**
 * The warning a teacher gets before GraderCraft prepares a folder for an AI
 * assistant on a system where the assistant cannot be fenced in (Windows,
 * where Claude Code has no sandbox). The server says whether it can
 * (`assistant_fenced` in the assistant overview) and refuses to make such a
 * folder until the teacher confirms; this asks them, in the app's usual
 * confirmation dialog.
 */
import { useState } from 'react';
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

/** What the teacher is told. */
export const UNFENCED_WARNING =
  "On Windows, GraderCraft cannot keep your assistant inside its folder. The commands it runs can read your other files, the course and GraderCraft's own key, and reach GraderCraft on this computer. Go on only if you trust the assistant with all of that.";

/** Something to do once the teacher has answered; `confirmed` is true when
 * they were warned and went on. */
type Go = (confirmed: boolean) => void;

/**
 * `ask(go)` runs `go` at once where the assistant is fenced (or before the
 * server has said), and otherwise only after the teacher confirms the
 * warning in `dialog`, which the caller renders.
 */
export function useUnfencedConfirm(fenced: boolean | undefined) {
  // The action waiting for an answer; a function in state is set through
  // a function, so React does not call it.
  const [waiting, setWaiting] = useState<Go | null>(null);
  const ask = (go: Go) => {
    if (fenced === false) setWaiting(() => go);
    else go(false);
  };
  const dialog = (
    <AlertDialog
      open={waiting !== null}
      onOpenChange={(open) => {
        if (!open) setWaiting(null);
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Your assistant is not fenced in</AlertDialogTitle>
          <AlertDialogDescription>{UNFENCED_WARNING}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Don&apos;t prepare it</AlertDialogCancel>
          <AlertDialogAction
            onClick={() => {
              const go = waiting;
              setWaiting(null);
              go?.(true);
            }}
          >
            Prepare it anyway
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
  return { ask, dialog };
}
