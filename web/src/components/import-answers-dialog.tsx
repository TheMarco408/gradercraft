import { useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { assistantQuery } from '@/api/assistant';
import { ApiError } from '@/api/client';
import {
  applyAnswerImport,
  makeHandwrittenKeyFolder,
  previewAnswerImport,
  previewKeyFolder,
} from '@/api/answer-import';
import {
  changeCount,
  defaultChoices,
  isApplicable,
  pointsDiffer,
  reviewKey,
  type AnswerImportReview,
  type ReviewRow,
  type RowChoice,
} from '@/lib/answer-import';
import { errorMessage } from '@/lib/error-message';
import { ErrorAlert } from './error-alert';
import { FileUpload } from './file-upload';
import { AssistantLink } from './handwriting-ai-off';
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from './ui/alert-dialog';
import { Button } from './ui/button';
import { Checkbox } from './ui/checkbox';
import { Textarea } from './ui/textarea';
import { useUnfencedConfirm } from './unfenced-confirm';

const STATUS_LABEL: Record<ReviewRow['status'], string> = {
  new: 'New',
  changed: 'Changed',
  unchanged: 'Unchanged',
  not_in_file: 'Not in the file',
};

const list = (values: readonly string[]) =>
  values.length ? values.join(' | ') : 'none';

const points = (value: number) =>
  `${value} ${value === 1 ? 'point' : 'points'}`;

/** One question of the review: before and after, and what to keep. */
function ReviewLine({
  row,
  choice,
  onChange,
}: {
  row: ReviewRow;
  choice: RowChoice;
  onChange: (choice: RowChoice) => void;
}) {
  const applicable = isApplicable(row);
  const muted = !applicable && !pointsDiffer(row);
  return (
    <li
      className={`grid gap-1 p-2 ${muted ? 'text-muted-foreground' : ''}`}
      data-status={row.status}
    >
      <div className="flex flex-wrap items-center gap-2">
        {applicable && (
          <Checkbox
            aria-label={`Keep the file's answer for question ${row.label}`}
            checked={choice.keep}
            onCheckedChange={(keep) =>
              onChange({ ...choice, keep: keep === true })
            }
          />
        )}
        <span className="font-medium">Question {row.label}</span>
        {row.version && <span>· version {row.version}</span>}
        <span className="text-muted-foreground">
          {STATUS_LABEL[row.status]}
        </span>
      </div>
      {row.status !== 'not_in_file' && (
        <p>
          <span className="text-muted-foreground">Answer: </span>
          {list(row.before_answers)}
          {row.status !== 'unchanged' && ` → ${list(row.after_answers)}`}
        </p>
      )}
      {row.status === 'not_in_file' && (
        <p>Answer kept: {list(row.before_answers)}</p>
      )}
      {row.rubric_after && row.rubric_after.length > 0 && (
        <p>
          <span className="text-muted-foreground">Rubric: </span>
          {list(row.rubric_before ?? [])} → {list(row.rubric_after)}
        </p>
      )}
      {row.problem && (
        <p role="alert" className="text-destructive">
          {row.problem} This row will not be applied.
        </p>
      )}
      {pointsDiffer(row) && (
        <label className="flex items-center gap-2">
          <Checkbox
            checked={choice.usePoints}
            onCheckedChange={(usePoints) =>
              onChange({ ...choice, usePoints: usePoints === true })
            }
          />
          <span>
            Use the file&apos;s points: {points(row.file_points as number)}{' '}
            (assignment: {points(row.before_points)})
          </span>
        </label>
      )}
    </li>
  );
}

/** The review: every question, then the rows of the file that matched none. */
export function ImportReviewList({
  review,
  choices,
  onChange,
}: {
  review: AnswerImportReview;
  choices: Record<string, RowChoice>;
  onChange: (key: string, choice: RowChoice) => void;
}) {
  const rows = review.rows ?? [];
  return (
    <div className="grid gap-3">
      {review.create && (
        <div>
          <p className="mb-1 text-sm">
            This assignment has no questions yet. Applying creates these{' '}
            {review.create.rows.length}, named Question 1, 2, … until you word
            them in Edit questions &amp; layout.
          </p>
          <ul
            aria-label="Questions to create"
            className="max-h-64 divide-y overflow-y-auto border text-sm"
          >
            {review.create.rows.map((row) => (
              <li key={row.label} className="p-2">
                <span className="font-medium">Question {row.label}</span>
                <span className="text-muted-foreground">
                  {' '}
                  · {list(row.answers)}
                  {row.points != null && ` · ${points(row.points)}`}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {rows.length > 0 && (
        <ul
          aria-label="Questions"
          className="max-h-80 divide-y overflow-y-auto border text-sm"
        >
          {rows.map((row) => (
            <ReviewLine
              key={reviewKey(row)}
              row={row}
              choice={
                choices[reviewKey(row)] ?? { keep: false, usePoints: false }
              }
              onChange={(choice) => onChange(reviewKey(row), choice)}
            />
          ))}
        </ul>
      )}
      {(review.unmatched ?? []).length > 0 && (
        <div>
          <p className="mb-1 text-sm font-medium">
            Rows of the file that match no question (nothing is applied for
            them)
          </p>
          <ul
            aria-label="Rows that match no question"
            className="max-h-40 divide-y overflow-y-auto border text-sm"
          >
            {(review.unmatched ?? []).map((row, index) => (
              <li key={`${row.label}-${index}`} className="p-2">
                <span className="font-medium">{row.label}</span>
                <span className="text-muted-foreground">
                  {' '}
                  · {list(row.answers)}
                  {row.points != null && ` · ${points(row.points)}`}
                </span>
                <p className="text-muted-foreground">{row.reason}</p>
              </li>
            ))}
          </ul>
        </div>
      )}
      {(review.problems ?? []).length > 0 && (
        <ul
          aria-label="Things that were skipped"
          className="text-sm text-muted-foreground"
        >
          {(review.problems ?? []).map((problem) => (
            <li key={problem}>{problem}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

/**
 * A copy of the assignment filled in by hand: the teacher's own AI assistant
 * reads it, and what it writes goes through the same review as a file.
 */
function HandwrittenChoices({
  assignmentId,
  file,
  folder,
  busy,
  onFolder,
  onReview,
  run,
}: {
  assignmentId: string;
  file: File;
  folder: { name: string; path: string } | null;
  busy: boolean;
  onFolder: (folder: { name: string; path: string }) => void;
  onReview: (review: AnswerImportReview, note: string) => void;
  run: (action: () => Promise<void>) => void;
}) {
  // Whether the assistant is fenced on this system: where it is not, the
  // teacher confirms a warning before the folder is made.
  const { data: overview } = useQuery(assistantQuery(assignmentId));
  const fence = useUnfencedConfirm(overview?.assistant_fenced);
  return (
    <div
      className="grid gap-3 border p-3 text-sm"
      aria-label="Handwritten answers"
    >
      {fence.dialog}
      <p>
        <span className="font-medium">{file.name}</span> is read by your AI
        assistant, since handwriting needs it. What it writes is shown for you
        to check; nothing goes into the answer key before you press Apply.
      </p>
      <div className="grid gap-2">
        {folder ? (
          <>
            <p>
              Folder ready: <code className="break-all">{folder.path}</code>.
              Open your assistant there and ask it to fill in the answers (see{' '}
              <AssistantLink assignmentId={assignmentId}>
                the assistant page
              </AssistantLink>
              ). It reads them from your filled-in copy; no student work is in
              the folder.
            </p>
            <div>
              <Button
                type="button"
                disabled={busy}
                onClick={() =>
                  run(async () =>
                    onReview(
                      await previewKeyFolder(assignmentId, folder.name),
                      'The assistant wrote this key.'
                    )
                  )
                }
              >
                Check what the assistant wrote
              </Button>
            </div>
          </>
        ) : (
          <>
            <p className="text-muted-foreground">
              Makes a folder with the blank assignment and your filled-in copy,
              and instructions to read the answers from it. No AI setup needed
              here.
            </p>
            <div>
              <Button
                type="button"
                disabled={busy}
                onClick={() =>
                  fence.ask((confirmed) =>
                    run(async () =>
                      onFolder(
                        await makeHandwrittenKeyFolder(
                          assignmentId,
                          file,
                          confirmed
                        )
                      )
                    )
                  )
                }
              >
                Prepare a folder for my AI assistant
              </Button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

/**
 * "Import answers…": choose a file (.md, .txt, .docx, a PDF with
 * text, .csv) or paste rows from a spreadsheet, read the review, keep or drop
 * each question, then Apply. Nothing is saved before Apply; the page's Undo
 * notice puts the key back in one step.
 */
export function ImportAnswersButton({
  assignmentId,
}: {
  assignmentId: string;
}) {
  const client = useQueryClient();
  const [open, setOpen] = useState(false);
  const [review, setReview] = useState<AnswerImportReview | null>(null);
  const [choices, setChoices] = useState<Record<string, RowChoice>>({});
  const [pasted, setPasted] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [handwritten, setHandwritten] = useState<File | null>(null);
  const [folder, setFolder] = useState<{ name: string; path: string } | null>(
    null
  );
  const [note, setNote] = useState('');
  const pending = useRef(false);
  const triggerRef = useRef<HTMLButtonElement>(null);

  function reset() {
    setReview(null);
    setChoices({});
    setPasted('');
    setError('');
    setHandwritten(null);
    setFolder(null);
    setNote('');
  }

  async function read(filename: string, content: Blob | string) {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError('');
    try {
      const result = await previewAnswerImport(assignmentId, filename, content);
      setReview(result);
      setChoices(defaultChoices(result.rows ?? []));
    } catch (cause) {
      const message = errorMessage(cause, 'Could not read that file.');
      // A scanned or handwritten PDF: offer the AI assistant for this file.
      if (
        content instanceof File &&
        cause instanceof ApiError &&
        cause.code === 'no_text_pdf'
      )
        setHandwritten(content);
      else setError(message);
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  /** One AI step at a time; a failure is shown and nothing is changed. */
  async function runAi(action: () => Promise<void>) {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError('');
    try {
      await action();
    } catch (cause) {
      setError(errorMessage(cause, 'Could not read the filled-in copy.'));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  function showReview(result: AnswerImportReview, message: string) {
    setReview(result);
    setChoices(defaultChoices(result.rows ?? []));
    setNote(message);
  }

  async function apply() {
    if (!review || pending.current) return;
    pending.current = true;
    setBusy(true);
    setError('');
    try {
      await applyAnswerImport(client, assignmentId, review, choices);
      setOpen(false);
      reset();
    } catch (cause) {
      setError(
        errorMessage(cause, 'Could not save the answers. Nothing was changed.')
      );
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  const count = review?.create
    ? review.create.rows.length
    : review
      ? changeCount(review.rows ?? [], choices)
      : 0;

  return (
    <>
      <Button
        ref={triggerRef}
        variant="outline"
        data-tone="blue"
        onClick={() => {
          reset();
          setOpen(true);
        }}
      >
        Import answers…
      </Button>
      <AlertDialog
        open={open}
        onOpenChange={(next) => {
          if (!pending.current) setOpen(next);
        }}
      >
        <AlertDialogContent finalFocus={triggerRef} className="sm:max-w-2xl">
          <AlertDialogHeader>
            <AlertDialogTitle>Import answers</AlertDialogTitle>
            <AlertDialogDescription>
              {review
                ? 'Check what the file would change. Nothing is saved until you press Apply, and Undo puts the answer key back.'
                : 'Bring in an answer key you already have: a .md, .txt or .docx file, a PDF with text, or a .csv (question, answer, points; separate several answers with |). The file is read on this computer. A copy of the assignment you filled in by hand is read by your AI assistant, and checked here first.'}
            </AlertDialogDescription>
          </AlertDialogHeader>
          {!review && handwritten && (
            <HandwrittenChoices
              assignmentId={assignmentId}
              file={handwritten}
              folder={folder}
              busy={busy}
              onFolder={setFolder}
              onReview={showReview}
              run={(action) => void runAi(action)}
            />
          )}
          {!review && !handwritten && (
            <div className="grid gap-3">
              <FileUpload
                title="Choose an answer key"
                description="Press the button, or drop a file here."
                buttonLabel={busy ? 'Reading…' : 'Browse files…'}
                inputLabel="Answer file"
                accept=".md,.txt,.text,.docx,.pdf,.csv,.tsv"
                disabled={busy}
                onFiles={([file]) => {
                  if (file) void read(file.name, file);
                }}
              />
              <label className="grid gap-1 text-sm">
                Or paste rows from a spreadsheet (question, answer, points)
                <Textarea
                  value={pasted}
                  rows={5}
                  disabled={busy}
                  placeholder={'1\tH2O | Water\t5\n2a\tB\t3'}
                  onChange={(event) => setPasted(event.target.value)}
                />
              </label>
              <div>
                <Button
                  type="button"
                  disabled={busy || !pasted.trim()}
                  onClick={() => void read('pasted.tsv', pasted)}
                >
                  {busy ? 'Reading…' : 'Read pasted rows'}
                </Button>
              </div>
              <FileUpload
                title="Or a copy of the assignment you filled in by hand"
                description="A PDF, read by your AI assistant."
                buttonLabel="Browse for a filled-in copy…"
                inputLabel="Filled-in assignment"
                accept=".pdf"
                disabled={busy}
                onFiles={([file]) => {
                  if (!file) return;
                  setError('');
                  setHandwritten(file);
                }}
              />
            </div>
          )}
          {review && note && (
            <p className="text-sm text-muted-foreground">{note}</p>
          )}
          {review && (
            <ImportReviewList
              review={review}
              choices={choices}
              onChange={(key, choice) =>
                setChoices((current) => ({ ...current, [key]: choice }))
              }
            />
          )}
          {error && <ErrorAlert error={error} />}
          <AlertDialogFooter>
            <AlertDialogCancel disabled={busy}>Cancel</AlertDialogCancel>
            {(review || handwritten) && (
              <Button
                type="button"
                variant="outline"
                disabled={busy}
                onClick={reset}
              >
                Choose another file
              </Button>
            )}
            {review && (
              <>
                <Button
                  type="button"
                  disabled={busy || count === 0}
                  onClick={() => void apply()}
                >
                  {busy ? 'Saving…' : `Apply${count ? ` (${count})` : ''}`}
                </Button>
              </>
            )}
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
