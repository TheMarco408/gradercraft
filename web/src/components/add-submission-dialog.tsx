/**
 * The dialog that adds one student's paper, for example one that was turned in
 * late: a PDF, and optionally whose it is, which version, and whether it was
 * late. The server then reads it like any scanned paper; the Submissions page
 * shows its row when it is ready.
 */
import { useRef, useState } from 'react';
import { Link } from '@tanstack/react-router';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { FileText, FileUp, TriangleAlert } from 'lucide-react';
import { cn } from 'cn';
import { outlineQuery } from '@/api/outline';
import type { Submission } from '@/api/queries';
import { studentName, type Student } from '@/api/roster';
import { scansQuery, uploadScan } from '@/api/scans';
import { ErrorAlert } from '@/components/error-alert';
import { VersionSelect } from '@/components/scan-version-select';
import { SteadyLabel } from '@/components/steady-label';
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import {
  Combobox,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxInput,
  ComboboxItem,
  ComboboxList,
  ComboboxTrigger,
} from '@/components/ui/combobox';
import { errorMessage } from '@/lib/error-message';
import { searchable } from '@/lib/search';

type Choice = { sid: string; name: string };

/** The student choice that leaves it to the name written on the paper. */
const FROM_PAPER: Choice = { sid: '', name: 'Read it from the paper' };

type Props = {
  assignmentId: string;
  /** The roster; empty hides the student choice. */
  students: Student[];
  /** The papers there are, to say when a student already has one. */
  submissions: Submission[];
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Called once the PDF has been sent. */
  onAdded: () => void;
};

export function AddSubmissionDialog(props: Props) {
  const [sending, setSending] = useState(false);
  return (
    <AlertDialog
      open={props.open}
      onOpenChange={(next, details) => {
        // Closing would hide whether the upload went through.
        if (sending) return details.cancel();
        props.onOpenChange(next);
      }}
    >
      <AlertDialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto data-[size=default]:sm:max-w-md">
        {/* Drawn only while open, so each opening starts empty. */}
        <AddForm {...props} sending={sending} setSending={setSending} />
      </AlertDialogContent>
    </AlertDialog>
  );
}

function AddForm({
  assignmentId,
  students,
  submissions,
  onOpenChange,
  onAdded,
  sending,
  setSending,
}: Props & { sending: boolean; setSending: (sending: boolean) => void }) {
  const client = useQueryClient();
  const input = useRef<HTMLInputElement>(null);
  const [file, setFile] = useState<File | null>(null);
  const [dragging, setDragging] = useState(false);
  const [student, setStudent] = useState<Choice>(FROM_PAPER);
  const [chosenVersion, setVersion] = useState('');
  const [late, setLate] = useState(false);
  const [percent, setPercent] = useState(0);
  const [error, setError] = useState('');
  // The outline says which versions can be cut from a paper.
  const outline = useQuery(outlineQuery(assignmentId));
  const versions = outline.data?.versions_with_regions;
  const several = (versions?.length ?? 0) > 1;
  const version = several ? chosenVersion : (versions?.[0] ?? '');

  const choices = [
    FROM_PAPER,
    ...students.map((item) => ({ sid: item.sid, name: studentName(item) })),
  ];
  const taken = student.sid
    ? submissions.filter((item) => item.student_id === student.sid)
    : [];
  const ready =
    file !== null && !!versions?.length && (!several || version) && !sending;

  function pick(next: File | undefined) {
    if (!next) return;
    if (!next.name.toLowerCase().endsWith('.pdf')) {
      setError('Choose a PDF file.');
      return;
    }
    setError('');
    setFile(next);
  }

  async function send() {
    if (!ready) return;
    setSending(true);
    setError('');
    setPercent(0);
    try {
      await uploadScan(assignmentId, file, setPercent, {
        sid: student.sid,
        version,
        late,
        // Only after the warning below has been shown.
        another: taken.length > 0,
      });
      onAdded();
      onOpenChange(false);
      await client.invalidateQueries({
        queryKey: scansQuery(assignmentId).queryKey,
      });
    } catch (cause) {
      setError(errorMessage(cause, 'Could not upload this PDF. Try again.'));
    } finally {
      setSending(false);
    }
  }

  return (
    <form
      className="grid gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        void send();
      }}
    >
      <AlertDialogHeader>
        <AlertDialogTitle>Add submission</AlertDialogTitle>
        <AlertDialogDescription>
          One student’s whole paper, as a PDF.
        </AlertDialogDescription>
      </AlertDialogHeader>

      <button
        type="button"
        disabled={sending}
        onClick={() => input.current?.click()}
        onDragOver={(event) => {
          event.preventDefault();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={(event) => {
          event.preventDefault();
          setDragging(false);
          pick(event.dataTransfer.files[0]);
        }}
        className={cn(
          'flex min-h-20 w-full items-center justify-center gap-2 border border-dashed px-3 py-4 text-sm outline-none hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring',
          dragging && 'bg-muted'
        )}
      >
        {file ? (
          <>
            <FileText className="size-4 shrink-0" aria-hidden="true" />
            <span className="min-w-0 truncate font-medium">{file.name}</span>
            <span className="shrink-0 text-muted-foreground underline">
              Change
            </span>
          </>
        ) : (
          <>
            <FileUp className="size-4 shrink-0" aria-hidden="true" />
            Choose a PDF, or drop it here
          </>
        )}
      </button>
      <input
        ref={input}
        type="file"
        accept="application/pdf,.pdf"
        aria-label="PDF file"
        hidden
        onChange={(event) => {
          pick(event.target.files?.[0]);
          event.target.value = '';
        }}
      />

      {students.length > 0 && (
        <div className="grid gap-1.5">
          <span className="text-sm text-muted-foreground" aria-hidden="true">
            Student (optional)
          </span>
          <Combobox
            items={choices}
            value={student}
            disabled={sending}
            itemToStringLabel={(item: Choice) => item.name}
            isItemEqualToValue={(item: Choice, value: Choice) =>
              item.sid === value.sid
            }
            filter={(item: Choice, query: string) => {
              const text = searchable(query);
              return (
                !text ||
                searchable(item.name).includes(text) ||
                searchable(item.sid).includes(text)
              );
            }}
            onValueChange={(next: Choice | null) =>
              setStudent(next ?? FROM_PAPER)
            }
          >
            <ComboboxTrigger
              aria-label={`Student: ${student.name}`}
              render={
                <Button
                  variant="outline"
                  className="w-full justify-between font-normal"
                />
              }
            >
              <span className="min-w-0 truncate">{student.name}</span>
            </ComboboxTrigger>
            <ComboboxContent>
              <ComboboxInput
                showTrigger={false}
                placeholder="Search by name or SID"
              />
              <ComboboxEmpty>No one on the roster matches.</ComboboxEmpty>
              <ComboboxList>
                {(item: Choice) => (
                  <ComboboxItem key={item.sid} value={item}>
                    <span className="min-w-0 truncate">{item.name}</span>
                    <span className="ms-auto shrink-0 text-muted-foreground tabular-nums">
                      {item.sid}
                    </span>
                  </ComboboxItem>
                )}
              </ComboboxList>
            </ComboboxContent>
          </Combobox>
        </div>
      )}

      {taken.length > 0 && (
        <p
          role="alert"
          className="flex gap-2 text-sm text-amber-700 dark:text-amber-500"
        >
          <TriangleAlert
            className="mt-0.5 size-4 shrink-0"
            aria-hidden="true"
          />
          {student.name} already has a submission (
          {taken.map((item) => `#${item.id}`).join(', ')}). Adding this one
          keeps both.
        </p>
      )}

      {several && (
        <VersionSelect
          id="add-submission-version"
          label="Version"
          versions={versions ?? []}
          value={version}
          emptyLabel="Choose a version"
          disabled={sending}
          stacked
          onChange={(next) => setVersion(next ?? '')}
        />
      )}

      <label className="flex min-h-8 items-center gap-2 text-sm">
        <Checkbox
          checked={late}
          disabled={sending}
          onCheckedChange={(checked) => setLate(checked === true)}
        />
        Turned in late
      </label>

      {versions?.length === 0 && (
        <p className="text-sm">
          Draw the outline first, so the answers can be cut from the paper.{' '}
          <Link
            to="/assignments/$assignmentId/outline"
            params={{ assignmentId }}
            className="underline underline-offset-4"
          >
            Draw the outline
          </Link>
        </p>
      )}
      {outline.error && <ErrorAlert error={outline.error} />}
      {error && <ErrorAlert error={error} />}

      <AlertDialogFooter>
        <AlertDialogCancel disabled={sending}>Cancel</AlertDialogCancel>
        <Button type="submit" disabled={!ready}>
          <SteadyLabel
            busy={sending}
            idle={taken.length > 0 ? 'Add anyway' : 'Add submission'}
            working={percent < 100 ? `Uploading… ${percent}%` : 'Uploading…'}
          />
        </Button>
      </AlertDialogFooter>
    </form>
  );
}
