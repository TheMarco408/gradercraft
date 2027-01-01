/**
 * The offer shown on Create assignment when an unfinished assignment was kept
 * (see `lib/new-assignment-draft.ts`): continue writing it, or delete it and
 * start over.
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
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import {
  changedInWords,
  draftTitle,
  type KeptDraft,
} from '@/lib/new-assignment-draft';

export function DraftOffer({
  draft,
  onContinue,
  onStartOver,
}: {
  draft: KeptDraft;
  onContinue: () => void;
  /** Called after the teacher confirmed; it deletes the draft. */
  onStartOver: () => void;
}) {
  const [asking, setAsking] = useState(false);
  const title = draftTitle(draft.source);
  return (
    <section
      aria-label="Unfinished assignment"
      className="mb-6 grid max-w-2xl gap-3 border p-4"
    >
      <div>
        <h2 className="font-medium wrap-anywhere">{title}</h2>
        <p className="text-muted-foreground">
          You have not created this assignment yet. Last changed{' '}
          {changedInWords(draft.changedAt)}.
        </p>
      </div>
      <div className="flex flex-wrap gap-3">
        <Button type="button" onClick={onContinue}>
          Continue your draft
        </Button>
        <AlertDialog open={asking} onOpenChange={setAsking}>
          <AlertDialogTrigger render={<Button variant="outline" />}>
            Start over
          </AlertDialogTrigger>
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>Delete this draft?</AlertDialogTitle>
              <AlertDialogDescription className="wrap-anywhere">
                “{title}” is deleted from this computer. This cannot be undone.
              </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>Cancel</AlertDialogCancel>
              <AlertDialogAction
                type="button"
                variant="warning"
                onClick={() => {
                  setAsking(false);
                  onStartOver();
                }}
              >
                Delete draft
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      </div>
    </section>
  );
}
