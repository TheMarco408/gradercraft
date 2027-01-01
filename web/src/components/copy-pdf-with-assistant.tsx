/**
 * Create assignment → Copy a PDF with your AI assistant. The teacher gives a
 * blank PDF, their own assistant copies it into an answer key in a folder of
 * its own, and the result opens in the editor as an unfinished assignment.
 * Folders made earlier stay listed until they are deleted.
 */
import { useCallback, useEffect, useState } from 'react';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import {
  deleteNewAssignmentFolder,
  makeNewAssignmentFolder,
  newAssignmentFoldersQuery,
  reviewNewAssignment,
  type NewAssignmentFolder,
  type NewAssignmentFolders,
  type NewAssignmentReview,
} from '@/api/new-assignment-folders';
import { OpenInstructions } from '@/components/assistant-instructions';
import { ErrorAlert } from '@/components/error-alert';
import { FileUpload } from '@/components/file-upload';
import { useUnfencedConfirm } from '@/components/unfenced-confirm';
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
import {
  draftTitle,
  storeNewAssignmentDraft,
  type KeptDraft,
} from '@/lib/new-assignment-draft';
import { when } from '@/lib/when';

/** What is told when the browser could not take the draft. */
const NOT_KEPT = {
  conflict:
    'Your unfinished assignment was just changed in another window, so it was not replaced. Open the result again.',
  unavailable:
    'This browser could not keep the assignment: its storage is full or turned off.',
};

/** "3 questions, 10 points". */
function counted({ questions, total_points: points }: NewAssignmentReview) {
  return `${questions} ${questions === 1 ? 'question' : 'questions'}, ${points} ${points === 1 ? 'point' : 'points'}`;
}

/** `draft` is the unfinished assignment kept under `draftKey`, if any;
 * `onOpen` opens the kept draft in the editor. */
export function CopyPdfWithAssistant({
  given,
  draftKey,
  draft,
  onOpen,
}: {
  given: NewAssignmentFolders;
  draftKey: string;
  draft: KeptDraft | null;
  onOpen: () => void;
}) {
  const queryClient = useQueryClient();
  const refresh = useCallback(
    () =>
      queryClient.invalidateQueries({
        queryKey: newAssignmentFoldersQuery.queryKey,
      }),
    [queryClient]
  );
  // The teacher comes back from the assistant's own window: look again
  // whether it has written its result.
  useEffect(() => {
    const look = () => void refresh();
    window.addEventListener('focus', look);
    return () => window.removeEventListener('focus', look);
  }, [refresh]);

  const fence = useUnfencedConfirm(given.assistant_fenced);
  const [percent, setPercent] = useState(0);
  const [wrongFile, setWrongFile] = useState('');
  const make = useMutation({
    mutationFn: ({ file, confirmed }: { file: File; confirmed: boolean }) => {
      setPercent(0);
      return makeNewAssignmentFolder(file, confirmed, setPercent);
    },
    onSuccess: refresh,
  });

  function choose(files: File[]) {
    const file = files[0];
    if (!file) return;
    if (!file.name.toLowerCase().endsWith('.pdf')) {
      setWrongFile('Choose a PDF file.');
      return;
    }
    setWrongFile('');
    fence.ask((confirmed) => make.mutate({ file, confirmed }));
  }

  return (
    <section
      aria-label="Copy a PDF with your AI assistant"
      className="mt-6 grid max-w-2xl gap-6"
    >
      <p className="text-sm text-muted-foreground">
        Your own assistant (Claude Code, Codex, Gemini CLI, …) copies a typed or
        scanned PDF into questions you can edit. It works in a folder beside the
        course. Nothing is created until you check the result and press Create.
      </p>
      <FileUpload
        title="Blank assignment PDF"
        description="Use a blank assignment, never a student's paper. Your assistant's service receives this PDF."
        buttonLabel={
          make.isPending
            ? percent < 100
              ? `Uploading ${percent}%`
              : 'Making the folder…'
            : 'Select PDF'
        }
        inputLabel="Blank assignment PDF"
        accept=".pdf,application/pdf"
        disabled={make.isPending}
        error={wrongFile || undefined}
        onFiles={choose}
      />
      {make.isError && (
        <ErrorAlert
          title="Nothing was given to the assistant."
          error={make.error}
        />
      )}
      {fence.dialog}
      {given.folders.map((folder, index) => (
        <FolderCard
          key={folder.name}
          folder={folder}
          prompt={given.prompt}
          newest={index === 0}
          draftKey={draftKey}
          draft={draft}
          onOpen={onOpen}
          onDeleted={refresh}
        />
      ))}
    </section>
  );
}

/** One PDF given to the assistant: how to start it, and its result. */
function FolderCard({
  folder,
  prompt,
  newest,
  draftKey,
  draft,
  onOpen,
  onDeleted,
}: {
  folder: NewAssignmentFolder;
  prompt: string;
  /** Its instructions are shown without asking. */
  newest: boolean;
  draftKey: string;
  draft: KeptDraft | null;
  onOpen: () => void;
  onDeleted: () => Promise<void>;
}) {
  // Delete asks for a second press.
  const [armed, setArmed] = useState(false);
  // A result to look at before it opens.
  const [asking, setAsking] = useState<NewAssignmentReview | null>(null);
  const [notKept, setNotKept] = useState('');
  const remove = useMutation({
    mutationFn: () => deleteNewAssignmentFolder(folder.name),
    onSuccess: onDeleted,
  });
  const review = useMutation({
    mutationFn: () => reviewNewAssignment(folder.name),
    onMutate: () => setNotKept(''),
    onSuccess: (result) => {
      if (result.qa_markdown === null) return;
      // Nothing to tell and nothing to lose: straight to the editor.
      if (result.warnings.length || draft) setAsking(result);
      else open(result);
    },
  });

  /** Keep the result as the unfinished assignment and open it. */
  function open(result: NewAssignmentReview) {
    setAsking(null);
    const kept = storeNewAssignmentDraft(
      draftKey,
      result.qa_markdown ?? '',
      draft
    );
    if (kept === 'kept') onOpen();
    else setNotKept(NOT_KEPT[kept]);
  }

  const errors = review.data?.errors ?? [];
  return (
    <section aria-label={folder.title} className="border p-4">
      <h3 className="font-medium wrap-anywhere">{folder.title}</h3>
      <p className="text-sm text-muted-foreground">Made {when(folder.made)}</p>
      <details className="mt-3 text-sm" open={newest}>
        <summary className="cursor-pointer">
          How to start your assistant
        </summary>
        <OpenInstructions folder={folder.path} prompt={prompt} />
      </details>
      <div className="mt-4 flex flex-wrap gap-2">
        <Button
          disabled={!folder.has_key || review.isPending}
          onClick={() => review.mutate()}
        >
          {review.isPending ? 'Checking the result…' : 'Open the result'}
        </Button>
        <Button
          variant={armed ? 'danger' : 'destructive'}
          disabled={remove.isPending}
          onClick={() => (armed ? remove.mutate() : setArmed(true))}
          onBlur={() => setArmed(false)}
        >
          {armed ? 'Really delete the folder?' : 'Delete folder'}
        </Button>
      </div>
      {!folder.has_key && (
        <p className="mt-2 text-sm text-muted-foreground">
          Your assistant has not written the result (qa.md) yet. This updates
          when you come back to this window.
        </p>
      )}
      {errors.length > 0 && (
        <ErrorAlert
          className="mt-3"
          title="The result has mistakes, so it was not opened."
          error={errors.join('\n')}
        >
          Ask your assistant to run check-key and fix them, then open the result
          again.
        </ErrorAlert>
      )}
      {review.isError && (
        <ErrorAlert
          className="mt-3"
          title="The result was not opened."
          error={review.error}
        />
      )}
      {notKept && (
        <ErrorAlert
          className="mt-3"
          title="The result was not opened."
          error={notKept}
        />
      )}
      {remove.isError && (
        <ErrorAlert
          className="mt-3"
          title="The folder was not deleted."
          error={remove.error}
        />
      )}
      <AlertDialog
        open={asking !== null}
        onOpenChange={(shown) => {
          if (!shown) setAsking(null);
        }}
      >
        {asking && (
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>
                {draft
                  ? 'Replace your unfinished assignment?'
                  : 'Open the result?'}
              </AlertDialogTitle>
              <AlertDialogDescription className="wrap-anywhere">
                {draft &&
                  `“${draftTitle(draft.source)}” is not created yet. Opening the result deletes it from this computer. This cannot be undone. `}
                Your assistant copied {counted(asking)}. Check them against the
                PDF.
              </AlertDialogDescription>
            </AlertDialogHeader>
            {asking.warnings.length > 0 && (
              <ul
                aria-label="Things to check"
                className="max-h-48 list-disc space-y-1 overflow-y-auto pl-5 text-sm wrap-anywhere"
              >
                {asking.warnings.map((warning, index) => (
                  <li key={index}>{warning}</li>
                ))}
              </ul>
            )}
            <AlertDialogFooter>
              <AlertDialogCancel>Cancel</AlertDialogCancel>
              <AlertDialogAction
                type="button"
                variant={draft ? 'warning' : 'default'}
                onClick={() => open(asking)}
              >
                {draft ? 'Replace it and open' : 'Open in the editor'}
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        )}
      </AlertDialog>
    </section>
  );
}
