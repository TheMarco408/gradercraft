/**
 * The "Download folder…" choice of an assignment's More menu: it keeps the
 * assignment as a folder to use again. A window first asks whether to put the
 * blank assignment PDF in, and lets the teacher look at it. At the computer running GraderCraft the
 * folder is written where the teacher chooses; elsewhere the browser downloads
 * it as a .zip file.
 */
import { useId, useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { LoaderCircle } from 'lucide-react';
import {
  blankPdfUrl,
  downloadAssignmentZip,
  saveAssignmentFolder,
} from '@/api/assignment-folder';
import { outlineQuery } from '@/api/outline';
import { serverInfoQuery } from '@/api/server';
import { errorMessage } from '@/lib/error-message';
import { ErrorAlert } from './error-alert';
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
import { Button } from './ui/button';
import { Checkbox } from './ui/checkbox';
import { DropdownMenuItem } from './ui/dropdown-menu';
import { Input } from './ui/input';
import { Label } from './ui/label';

type Step =
  | { kind: 'asking' }
  | { kind: 'working'; here: boolean }
  | { kind: 'done'; message: string; problems: string[] }
  | { kind: 'failed'; error: string; here: boolean };

/**
 * The menu item and its dialog. They are returned apart because the menu
 * closes, and its items go away, as soon as one is chosen: put `item` in the
 * menu and `dialog` outside it.
 */
export function useDownloadFolder(
  assignment: { id: string; title: string },
  /** Whether the page has changes the folder will not have. */
  unsaved = false
) {
  const client = useQueryClient();
  const id = useId();
  const [step, setStep] = useState<Step | null>(null);
  const [path, setPath] = useState('');
  const [includePdf, setIncludePdf] = useState(true);
  // Read when the window opens, for the names of the versions.
  const outline = useQuery({
    ...outlineQuery(assignment.id),
    enabled: step !== null,
  });
  const pending = useRef(false);

  async function start(typed?: string) {
    if (pending.current) return;
    pending.current = true;
    // Until the server says otherwise, assume this is its computer.
    let here = true;
    try {
      here =
        (await client.fetchQuery(serverInfoQuery)).can_open_folders === true;
      setStep({ kind: 'working', here });
      if (here) {
        const saved = await saveAssignmentFolder(
          assignment.id,
          includePdf,
          typed
        );
        // The folder window was closed: back to the question.
        setStep(
          saved.path === null
            ? { kind: 'asking' }
            : {
                kind: 'done',
                message: `Saved to ${saved.name}`,
                problems: saved.problems,
              }
        );
      } else {
        const { blob, problems } = await downloadAssignmentZip(
          assignment.id,
          includePdf
        );
        const link = document.createElement('a');
        link.href = URL.createObjectURL(blob);
        // The browser itself removes characters a file name cannot have.
        link.download = `${assignment.title}.zip`;
        link.click();
        URL.revokeObjectURL(link.href);
        setStep({
          kind: 'done',
          message:
            'Your browser downloaded it as a .zip file. Unzip it to use the folder.',
          problems,
        });
      }
    } catch (cause) {
      setStep({
        kind: 'failed',
        error: errorMessage(cause, 'Could not save the folder.'),
        here,
      });
    } finally {
      pending.current = false;
    }
  }

  const item = (
    <DropdownMenuItem
      onClick={() => {
        setIncludePdf(true);
        setStep({ kind: 'asking' });
      }}
    >
      Download folder…
    </DropdownMenuItem>
  );

  const dialog = (
    <AlertDialog
      open={step !== null}
      onOpenChange={(open) => {
        if (!open && !pending.current) setStep(null);
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Download folder</AlertDialogTitle>
          <AlertDialogDescription>
            The answer key and its pictures, to use again later. No student work
            or grades.
          </AlertDialogDescription>
        </AlertDialogHeader>
        {step?.kind === 'asking' && (
          <div className="grid gap-3 text-sm">
            <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
              <div className="flex items-center gap-2">
                <Checkbox
                  id={`${id}-pdf`}
                  checked={includePdf}
                  onCheckedChange={setIncludePdf}
                />
                <Label htmlFor={`${id}-pdf`} className="text-sm">
                  Include the blank assignment PDF
                </Label>
              </div>
              {outline.data?.versions.map((version) => (
                <a
                  key={version}
                  href={blankPdfUrl(assignment.id, version)}
                  target="_blank"
                  rel="noreferrer"
                  className="underline underline-offset-4"
                >
                  {/* An assignment without versions has one, named "". */}
                  {version ? `View version ${version}` : 'View PDF'}
                </a>
              ))}
            </div>
            {unsaved && (
              <p className="text-muted-foreground">
                Your unsaved changes will not be in the folder. Save them first
                to include them.
              </p>
            )}
          </div>
        )}
        {step?.kind === 'working' && (
          <p role="status" className="flex items-center gap-2 text-sm">
            <LoaderCircle
              className="size-4 motion-safe:animate-spin"
              aria-hidden="true"
            />
            {step.here
              ? 'Choose where to save it, in the window that opened…'
              : 'Preparing the download…'}
          </p>
        )}
        {step?.kind === 'done' && (
          <div className="grid gap-2 text-sm">
            <p role="status" className="break-words">
              {step.message}
            </p>
            {step.problems.length > 0 && (
              <ul aria-label="Not included" className="list-disc pl-5">
                {step.problems.map((problem) => (
                  <li key={problem}>{problem}</li>
                ))}
              </ul>
            )}
          </div>
        )}
        {step?.kind === 'failed' && (
          <>
            <ErrorAlert error={step.error} />
            {step.here && (
              // For a computer where no folder window can be shown.
              <form
                className="grid gap-2"
                onSubmit={(event) => {
                  event.preventDefault();
                  if (path.trim()) void start(path.trim());
                }}
              >
                <Label htmlFor={`${id}-path`} className="text-sm">
                  Or type the folder to save it in
                </Label>
                <div className="flex gap-2">
                  <Input
                    id={`${id}-path`}
                    value={path}
                    spellCheck={false}
                    placeholder="/Users/you/Documents"
                    onChange={(event) => setPath(event.target.value)}
                  />
                  <Button type="submit" disabled={!path.trim()}>
                    Save there
                  </Button>
                </div>
              </form>
            )}
          </>
        )}
        <AlertDialogFooter>
          <AlertDialogCancel disabled={step?.kind === 'working'}>
            {step?.kind === 'asking' ? 'Cancel' : 'Close'}
          </AlertDialogCancel>
          {step?.kind === 'asking' && (
            <AlertDialogAction type="button" onClick={() => void start()}>
              Download
            </AlertDialogAction>
          )}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );

  return { item, dialog };
}
