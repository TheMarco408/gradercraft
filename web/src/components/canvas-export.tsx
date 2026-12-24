import { useEffect, useState, type FormEvent } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { FileSpreadsheet, GraduationCap, Send } from 'lucide-react';
import {
  canvasAssignmentsQuery,
  canvasCoursesQuery,
  canvasGradesQuery,
  canvasJobActive,
  canvasPostJobQuery,
  canvasStatusQuery,
  cancelCanvasPost,
  connectCanvas,
  disconnectCanvas,
  fillGradebook,
  gradebookColumns,
  startCanvasPost,
  type CanvasPostJob,
  type GradebookColumn,
  type GradebookResult,
} from '@/api/canvas';
import { errorMessage } from '@/lib/error-message';
import type { Column } from '@/lib/grade-columns';
import { HandBackCheck } from './hand-back-check';
import { Button } from './ui/button';
import { Checkbox } from './ui/checkbox';
import { Input } from './ui/input';
import { Label } from './ui/label';
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from './ui/sheet';
import { Tabs, TabsContent, TabsList, TabsTrigger } from './ui/tabs';

/** Makes a tab a large button: outlined, and filled with the main color once
 * chosen, so it is clear that both can be pressed. */
const choiceClass =
  'h-auto cursor-pointer items-start justify-start gap-3 rounded-md border-input bg-background p-3 text-start text-sm whitespace-normal text-foreground hover:border-primary hover:bg-primary/10 dark:text-foreground data-active:border-primary data-active:bg-primary data-active:text-primary-foreground data-active:hover:text-primary-foreground dark:data-active:border-primary dark:data-active:bg-primary dark:data-active:text-primary-foreground';

const NEW_COLUMN = '__new__';
const selectClass =
  'h-8 w-full min-w-0 rounded-md border border-input bg-transparent px-2 text-sm disabled:opacity-50';

function plural(count: number, noun: string) {
  return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

function saveText(text: string, filename: string) {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([text], { type: 'text/csv' }));
  link.download = filename;
  link.click();
  URL.revokeObjectURL(link.href);
}

/** Which papers can go to Canvas, and why the others cannot. */
function GradesSummary({
  assignmentId,
  partial,
}: {
  assignmentId: string;
  partial: boolean;
}) {
  const { data, error } = useQuery(canvasGradesQuery(assignmentId, partial));
  if (error) return <p className="text-destructive">{errorMessage(error)}</p>;
  if (!data) return <p className="text-muted-foreground">Checking grades…</p>;
  const held = data.grades.filter((row) => row.status !== 'ready');
  return (
    <div className="grid gap-1">
      <p>
        {data.ready} of {plural(data.grades.length, 'paper')} ready for Canvas
        {data.curved && ' (curved scores)'}.
      </p>
      {held.length > 0 && (
        <details className="text-muted-foreground">
          <summary className="cursor-pointer">
            {plural(held.length, 'paper')} held back
          </summary>
          <ul className="mt-1 list-disc pl-5">
            {held.map((row) => (
              <li key={row.submission_id} className="wrap-anywhere">
                {row.student_name || `Submission ${row.submission_id}`}:{' '}
                {row.reason}
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}

function GradebookTab({
  assignmentId,
  title,
  partial,
}: {
  assignmentId: string;
  title: string;
  partial: boolean;
}) {
  const [file, setFile] = useState<{ name: string; text: string } | null>(null);
  const [columns, setColumns] = useState<GradebookColumn[]>([]);
  const [column, setColumn] = useState(NEW_COLUMN);
  const [newName, setNewName] = useState(title);
  const [result, setResult] = useState<GradebookResult | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  async function choose(chosen: File | undefined) {
    if (!chosen) return;
    setError('');
    setResult(null);
    try {
      const text = await chosen.text();
      const found = await gradebookColumns(assignmentId, text);
      setFile({ name: chosen.name, text });
      setColumns(found);
      const match = found.find(
        (item) => item.title.trim().toLowerCase() === title.trim().toLowerCase()
      );
      setColumn(match ? match.heading : NEW_COLUMN);
    } catch (caught) {
      setFile(null);
      setError(errorMessage(caught));
    }
  }

  async function fill() {
    if (!file) return;
    setBusy(true);
    setError('');
    try {
      const filled = await fillGradebook(
        assignmentId,
        file.text,
        column === NEW_COLUMN ? newName : column,
        partial
      );
      setResult(filled);
      saveText(filled.csv, filled.filename);
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="grid gap-4">
      <p className="text-muted-foreground">
        Works without connecting to Canvas. In Canvas, open Grades → Export →
        Export Entire Gradebook, choose that file here, then upload the file
        GraderCraft gives back with Grades → Import. Comments are not imported
        this way; send them with “Send to Canvas”.
      </p>
      <div className="grid gap-1.5">
        <Label htmlFor="canvas-gradebook-file">Canvas gradebook export</Label>
        <Input
          id="canvas-gradebook-file"
          type="file"
          accept=".csv,text/csv"
          onChange={(event) => {
            void choose(event.target.files?.[0]);
            event.target.value = '';
          }}
        />
        {file && <p className="text-muted-foreground">{file.name}</p>}
      </div>
      {file && (
        <div className="grid gap-1.5">
          <Label htmlFor="canvas-gradebook-column">Column to fill</Label>
          <select
            id="canvas-gradebook-column"
            className={selectClass}
            value={column}
            onChange={(event) => setColumn(event.target.value)}
          >
            {columns.map((item) => (
              <option key={item.heading} value={item.heading}>
                {item.heading}
              </option>
            ))}
            <option value={NEW_COLUMN}>New assignment column…</option>
          </select>
          {column === NEW_COLUMN && (
            <Input
              aria-label="New column name"
              value={newName}
              onChange={(event) => setNewName(event.target.value)}
            />
          )}
        </div>
      )}
      {error && (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
      {result && (
        <p role="status">
          Downloaded “{result.filename}”: {plural(result.filled, 'score')}{' '}
          {result.created ? 'in a new column' : `in ${result.column}`}
          {result.without_grade > 0 &&
            `; ${plural(result.without_grade, 'student')} left as they were`}
          {result.not_in_gradebook.length > 0 &&
            `; not in the gradebook: ${result.not_in_gradebook.join(', ')}`}
          .
        </p>
      )}
      {result && (result.zero_matched ?? []).length > 0 && (
        <p role="status" className="text-amber-700 dark:text-amber-400">
          No gradebook row had these IDs exactly, so they were matched after
          ignoring leading zeros. Check them before importing:{' '}
          {(result.zero_matched ?? []).join('; ')}.
        </p>
      )}
      <div>
        <Button
          disabled={!file || busy || (column === NEW_COLUMN && !newName.trim())}
          onClick={() => void fill()}
        >
          {busy ? 'Filling…' : 'Download filled gradebook'}
        </Button>
      </div>
    </div>
  );
}

function ConnectForm({ onDone }: { onDone: (account: string) => void }) {
  const client = useQueryClient();
  const [address, setAddress] = useState('');
  const [token, setToken] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError('');
    try {
      const connected = await connectCanvas(address, token);
      setToken('');
      client.setQueryData(canvasStatusQuery.queryKey, connected.status);
      onDone(connected.account);
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setBusy(false);
    }
  }
  return (
    <form className="grid gap-3" onSubmit={(event) => void submit(event)}>
      <p className="text-muted-foreground">
        In Canvas, open Account → Settings → New Access Token, and paste it
        here. It is kept in this computer's password store, never in a file.
      </p>
      <div className="grid gap-1.5">
        <Label htmlFor="canvas-address">Canvas address</Label>
        <Input
          id="canvas-address"
          placeholder="school.instructure.com"
          value={address}
          onChange={(event) => setAddress(event.target.value)}
        />
      </div>
      <div className="grid gap-1.5">
        <Label htmlFor="canvas-token">Access token</Label>
        <Input
          id="canvas-token"
          type="password"
          autoComplete="off"
          value={token}
          onChange={(event) => setToken(event.target.value)}
        />
      </div>
      {error && (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
      <div>
        <Button
          type="submit"
          disabled={busy || !address.trim() || !token.trim()}
        >
          {busy ? 'Checking…' : 'Connect'}
        </Button>
      </div>
    </form>
  );
}

function postSummary(job: CanvasPostJob) {
  if (job.status === 'failed') return job.message;
  if (job.status === 'starting') return 'Connecting to Canvas…';
  if (job.status === 'cancelling') return 'Stopping after the current student…';
  if (job.status === 'running')
    return `Sending to Canvas: ${job.done} of ${job.total}`;
  const failures = job.failures ?? [];
  const parts = [
    `${plural(job.posted ?? 0, 'grade')} sent to Canvas`,
    ...(failures.length ? [`${failures.length} failed`] : []),
    ...(job.not_ready ? [`${job.not_ready} held back`] : []),
    ...(job.skipped_unchanged
      ? [`${job.skipped_unchanged} skipped: Canvas already has them`]
      : []),
  ];
  return (job.status === 'cancelled' ? 'Stopped. ' : '') + parts.join(' · ');
}

function SendTab({
  assignmentId,
  partial,
}: {
  assignmentId: string;
  partial: boolean;
}) {
  const client = useQueryClient();
  const status = useQuery(canvasStatusQuery);
  const connected = Boolean(status.data?.token_saved);
  const courses = useQuery({ ...canvasCoursesQuery, enabled: connected });
  const [courseId, setCourseId] = useState<number | null>(null);
  const assignments = useQuery({
    ...canvasAssignmentsQuery(courseId ?? 0),
    enabled: connected && courseId !== null,
  });
  const [canvasAssignment, setCanvasAssignment] = useState<number | null>(null);
  const [attach, setAttach] = useState(false);
  const [gradesOnly, setGradesOnly] = useState(false);
  const [resend, setResend] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [account, setAccount] = useState('');
  const [error, setError] = useState('');
  const sentTo =
    courseId !== null && canvasAssignment !== null
      ? { courseId, canvasAssignmentId: canvasAssignment }
      : null;
  const grades = useQuery(canvasGradesQuery(assignmentId, partial, sentTo));
  const jobQuery = canvasPostJobQuery(assignmentId);
  const { data: job } = useQuery({ ...jobQuery, enabled: connected });
  const running = canvasJobActive(job);
  const finished = job && !running;
  useEffect(() => {
    // What was sent changes when a send ends: refresh the "already sent" counts.
    if (finished)
      void client.invalidateQueries({
        queryKey: ['assignments', assignmentId, 'canvas', 'grades'],
      });
  }, [finished, client, assignmentId]);

  if (status.error)
    return <p className="text-destructive">{errorMessage(status.error)}</p>;
  if (!status.data) return <p className="text-muted-foreground">Loading…</p>;
  if (!connected)
    return status.data.can_configure ? (
      <ConnectForm onDone={setAccount} />
    ) : (
      <p className="text-muted-foreground">
        Canvas isn't connected. Connect it from the computer GraderCraft runs
        on.
      </p>
    );

  const course = courses.data?.find((item) => item.id === courseId);
  const target = assignments.data?.find((item) => item.id === canvasAssignment);
  const host = status.data.base_url.replace(/^https?:\/\//, '');
  const ready = grades.data?.ready ?? 0;
  const heldBack = grades.data?.held_back ?? 0;
  // Papers kept back because the AI or an assistant gave a score that no
  // person confirmed; the server never sends them.
  const aiUnconfirmed = grades.data?.ai_unconfirmed ?? 0;
  const alreadySent = grades.data?.already_sent ?? 0;
  const changedSince = grades.data?.changed_since_sent ?? 0;
  const toSend = resend ? ready : ready - alreadySent;

  async function send() {
    if (courseId === null || canvasAssignment === null) return;
    setError('');
    try {
      client.setQueryData(
        jobQuery.queryKey,
        await startCanvasPost(assignmentId, {
          course_id: courseId,
          assignment_id: canvasAssignment,
          partial,
          attach_feedback: attach && !gradesOnly,
          confirm_send: true,
          grades_only: gradesOnly,
          resend_unchanged: resend,
        })
      );
      setConfirming(false);
    } catch (caught) {
      setError(errorMessage(caught));
    }
  }

  async function disconnect() {
    await disconnectCanvas();
    await client.invalidateQueries({ queryKey: ['canvas'] });
  }

  return (
    <div className="grid gap-4">
      <p className="text-muted-foreground">
        Connected to {host}
        {account && ` as ${account}`}.{' '}
        {status.data.can_configure && (
          <button
            type="button"
            className="underline underline-offset-4"
            onClick={() => void disconnect()}
          >
            Disconnect
          </button>
        )}
      </p>
      <div className="grid gap-1.5">
        <Label htmlFor="canvas-course">Canvas course</Label>
        <select
          id="canvas-course"
          className={selectClass}
          value={courseId ?? ''}
          disabled={running || !courses.data}
          onChange={(event) => {
            setCourseId(event.target.value ? Number(event.target.value) : null);
            setCanvasAssignment(null);
            setConfirming(false);
          }}
        >
          <option value="">
            {courses.isLoading ? 'Loading courses…' : 'Choose a course'}
          </option>
          {courses.data?.map((item) => (
            <option key={item.id} value={item.id}>
              {item.course_code ? `${item.course_code} · ` : ''}
              {item.name}
            </option>
          ))}
        </select>
        {courses.error && (
          <p className="text-destructive">{errorMessage(courses.error)}</p>
        )}
      </div>
      {courseId !== null && (
        <div className="grid gap-1.5">
          <Label htmlFor="canvas-assignment">Canvas assignment</Label>
          <select
            id="canvas-assignment"
            className={selectClass}
            value={canvasAssignment ?? ''}
            disabled={running || !assignments.data}
            onChange={(event) => {
              setCanvasAssignment(
                event.target.value ? Number(event.target.value) : null
              );
              setConfirming(false);
            }}
          >
            <option value="">
              {assignments.isLoading
                ? 'Loading assignments…'
                : 'Choose an assignment'}
            </option>
            {assignments.data?.map((item) => (
              <option key={item.id} value={item.id}>
                {item.name}
                {item.points_possible !== null &&
                  ` (${item.points_possible} pts)`}
              </option>
            ))}
          </select>
        </div>
      )}
      <Label className="flex items-center gap-2 text-sm leading-normal font-normal">
        <Checkbox
          checked={gradesOnly}
          disabled={running}
          onCheckedChange={(checked) => setGradesOnly(Boolean(checked))}
        />
        Grades only: no comments and no feedback PDFs
      </Label>
      <Label className="flex items-center gap-2 text-sm leading-normal font-normal">
        <Checkbox
          checked={attach && !gradesOnly}
          disabled={running || gradesOnly}
          onCheckedChange={(checked) => setAttach(Boolean(checked))}
        />
        Attach each student's feedback PDF (create them first)
      </Label>
      {target && alreadySent + changedSince > 0 && (
        <div className="grid gap-1.5 rounded-md border border-amber-500/50 p-3">
          <p>
            {alreadySent > 0 &&
              `${plural(alreadySent, 'student')} already have this grade and comment in Canvas. `}
            {changedSince > 0 &&
              `${plural(changedSince, 'student')} were sent before with a different grade or comment${
                gradesOnly
                  ? ''
                  : '; sending again adds another comment (choose “Grades only” to avoid that)'
              }. `}
          </p>
          {alreadySent > 0 && (
            <Label className="flex items-center gap-2 text-sm leading-normal font-normal">
              <Checkbox
                checked={resend}
                disabled={running}
                onCheckedChange={(checked) => setResend(Boolean(checked))}
              />
              Send those again too (repeats their comments)
            </Label>
          )}
        </div>
      )}
      {error && (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
      {job && (
        <p
          role={job.status === 'failed' ? 'alert' : 'status'}
          className={job.status === 'failed' ? 'text-destructive' : undefined}
        >
          {postSummary(job)}
        </p>
      )}
      {job && (job.failures ?? []).length > 0 && (
        <ul className="list-disc pl-5 text-destructive">
          {(job.failures ?? []).map((failure) => (
            <li key={failure.student} className="wrap-anywhere">
              {failure.student}: {failure.error}
            </li>
          ))}
        </ul>
      )}
      {confirming && course && target ? (
        <div className="grid gap-2 rounded-md border p-3">
          <p>
            Send {plural(toSend, 'score')}
            {gradesOnly
              ? ' only, with no comments'
              : ' with a comment of the rubric items and score for each question, plus feedback a person wrote or approved'}
            {attach && !gradesOnly && ', and feedback PDFs'} to “{target.name}”
            in {course.name} on {host}? Students may see them right away, unless
            the assignment's grades are hidden in Canvas.
          </p>
          {!gradesOnly && (
            <p className="text-muted-foreground">
              Not included: AI analysis, the AI tag
              {heldBack > 0 &&
                `, and unreviewed AI feedback (${plural(heldBack, 'question')} held back until a person confirms it)`}
              .
            </p>
          )}
          {aiUnconfirmed > 0 && (
            <p className="text-muted-foreground">
              {aiUnconfirmed === 1
                ? '1 paper has AI scores'
                : `${aiUnconfirmed} papers have AI scores`}{' '}
              nobody confirmed; they are not sent. Confirm them on the Grade
              page first.
            </p>
          )}
          {alreadySent > 0 && !resend && (
            <p className="text-muted-foreground">
              {plural(alreadySent, 'student')} already in Canvas will be
              skipped.
            </p>
          )}
          <div className="flex gap-2">
            <Button onClick={() => void send()}>Send to Canvas</Button>
            <Button variant="outline" onClick={() => setConfirming(false)}>
              Cancel
            </Button>
          </div>
        </div>
      ) : (
        <div className="flex gap-2">
          <Button
            disabled={running || !target || ready === 0 || toSend === 0}
            onClick={() => setConfirming(true)}
          >
            Send {plural(ready, 'grade')}…
          </Button>
          {running && (
            <Button
              variant="outline"
              disabled={job?.status === 'cancelling'}
              onClick={() => void cancelCanvasPost(assignmentId)}
            >
              Stop
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

/** The Review page's way to Canvas. */
export function CanvasExport({
  assignmentId,
  title,
  columnsOf,
}: {
  assignmentId: string;
  title: string;
  /** The questions of a paper, for the numbers printed on it. */
  columnsOf?: (submissionId: number | null) => Column[];
}) {
  const [open, setOpen] = useState(false);
  const [partial, setPartial] = useState(false);
  return (
    <>
      <Button variant="info" onClick={() => setOpen(true)}>
        <GraduationCap aria-hidden="true" />
        Canvas
      </Button>
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetContent className="gap-0 overflow-y-auto text-sm data-[side=right]:w-full data-[side=right]:sm:max-w-xl">
          <SheetHeader>
            <SheetTitle className="text-base">Grades to Canvas</SheetTitle>
            <SheetDescription className="text-sm">
              Students are matched by student ID, which Canvas calls the SIS
              User ID.
            </SheetDescription>
          </SheetHeader>
          {open && (
            <div className="grid gap-4 px-4 pb-6">
              <HandBackCheck
                assignmentId={assignmentId}
                columnsOf={columnsOf}
              />
              <GradesSummary assignmentId={assignmentId} partial={partial} />
              <Label className="flex items-center gap-2 text-sm leading-normal font-normal">
                <Checkbox
                  checked={partial}
                  onCheckedChange={(checked) => setPartial(Boolean(checked))}
                />
                Include papers with ungraded questions (they count as 0)
              </Label>
              <Tabs defaultValue="gradebook" className="gap-4">
                <div className="grid gap-2">
                  <h3 id="canvas-way" className="font-semibold">
                    Choose how to send the grades
                  </h3>
                  <TabsList
                    aria-labelledby="canvas-way"
                    className="grid h-auto! w-full grid-cols-1 items-stretch gap-2 bg-transparent p-0 sm:grid-cols-2"
                  >
                    <TabsTrigger value="gradebook" className={choiceClass}>
                      <FileSpreadsheet aria-hidden="true" className="mt-0.5" />
                      <span>
                        <span className="block font-semibold">
                          Gradebook file
                        </span>
                        <span className="block font-normal">
                          Fill in a file and upload it to Canvas yourself
                        </span>
                      </span>
                    </TabsTrigger>
                    <TabsTrigger value="send" className={choiceClass}>
                      <Send aria-hidden="true" className="mt-0.5" />
                      <span>
                        <span className="block font-semibold">
                          Send to Canvas
                        </span>
                        <span className="block font-normal">
                          Connect once, then send grades from here
                        </span>
                      </span>
                    </TabsTrigger>
                  </TabsList>
                </div>
                <TabsContent value="gradebook">
                  <GradebookTab
                    assignmentId={assignmentId}
                    title={title}
                    partial={partial}
                  />
                </TabsContent>
                <TabsContent value="send">
                  <SendTab assignmentId={assignmentId} partial={partial} />
                </TabsContent>
              </Tabs>
            </div>
          )}
        </SheetContent>
      </Sheet>
    </>
  );
}
