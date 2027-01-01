/**
 * The Submissions page: whose paper each submission is, how far it is graded,
 * whether it was late, and which students have none. Instructors also add one
 * student's paper here.
 */
import {
  Fragment,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { Link } from '@tanstack/react-router';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  ArrowRight,
  Check,
  ChevronDown,
  CircleCheck,
  Clock,
  FileText,
  FileUp,
  LoaderCircle,
  Undo2,
  PenLine,
  Plus,
  SearchX,
  TriangleAlert,
  UserCheck,
} from 'lucide-react';
import { cn } from 'cn';
import { workspaceUrl } from '@/api/client';
import { authQuery, isInstructor } from '@/api/auth';
import {
  removalInvalidations,
  removedSubmissionsQuery,
  restoreSubmission,
  type RemovedSubmission,
} from '@/api/submission-removal';
import { RemoveSubmissionDialog } from '@/components/remove-submission-dialog';
import {
  matchRoster,
  rosterQuery,
  setStudent,
  studentName,
  type Student,
} from '@/api/roster';
import { setLate, submissionsQuery, type Submission } from '@/api/queries';
import {
  studentSuggestionsQuery,
  suggestStudent,
  type StudentSuggestion,
} from '@/api/student-suggestions';
import { outlineQuery } from '@/api/outline';
import {
  scanBusy,
  scansQuery,
  studentUploads,
  uploadScan,
  type ScanBatch,
  type StudentUpload,
} from '@/api/scans';
import { AddSubmissionDialog } from '@/components/add-submission-dialog';
import { submissionsRoute } from '@/router';
import { useRowsInTwoSteps } from '@/hooks/use-rows-in-two-steps';
import { errorMessage } from '@/lib/error-message';
import { searchable } from '@/lib/search';
import { unconfirmed } from '@/lib/unconfirmed';
import { ConfirmMatches } from '@/components/confirm-matches';
import { StudentSuggestions } from '@/components/student-suggestions';
import { ReadAnswers } from '@/components/read-answers';
import { PageHeading } from '@/components/page-heading';
import { FilterTabs } from '@/components/filter-tabs';
import { TableEmpty } from '@/components/table-empty';
import { ErrorAlert } from '@/components/error-alert';
import {
  FilterField,
  PeopleCell,
  PeopleHead,
  PeopleRow,
  PeopleTable,
} from '@/components/people-table';
import { Button, buttonVariants } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import {
  Popover,
  PopoverContent,
  PopoverTitle,
  PopoverTrigger,
} from '@/components/ui/popover';
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip';
import {
  Combobox,
  ComboboxCollection,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxGroup,
  ComboboxInput,
  ComboboxItem,
  ComboboxLabel,
  ComboboxList,
  ComboboxTrigger,
} from '@/components/ui/combobox';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from '@/components/ui/empty';

type Identity = Pick<Submission, 'student_name' | 'student_id'>;
type Filter = 'all' | 'attention' | 'automatic' | 'missing' | 'late';
type Problem =
  | { kind: 'unnamed' }
  | { kind: 'read' }
  | { kind: 'duplicate'; others: number[] }
  | { kind: 'off-roster' };
type Row = { submission: Submission; problem: Problem | null };

const isMatched = (row: Row) =>
  row.submission.match_percent !== null && !row.submission.read_from_page;

const collator = new Intl.Collator(undefined, { sensitivity: 'base' });
const byName = (a: Student, b: Student) =>
  collator.compare(studentName(a), studentName(b));

export default function SubmissionsPage() {
  const loaded = submissionsRoute.useLoaderData();
  const { assignment } = loaded;
  const query = useQuery({
    ...submissionsQuery(assignment.id),
    initialData: loaded.submissions,
  });
  // Graders cannot list the roster; matching still works for them on the server.
  const roster = useQuery({
    ...rosterQuery,
    initialData: loaded.students ?? undefined,
    enabled: loaded.students !== null,
  });
  const client = useQueryClient();
  const auth = useQuery(authQuery).data;
  const instructor = isInstructor(auth);
  // A grader cannot replace a paper's student, only suggest another. Wait for
  // the answer about who this is, so an instructor is never shown that form.
  const suggestOnly = auth !== undefined && !instructor;
  const suggestions = useQuery({
    ...studentSuggestionsQuery(assignment.id),
    enabled: suggestOnly,
  });
  const suggested = new Map(
    (suggestOnly ? (suggestions.data ?? []) : []).map((item) => [
      item.submission_id,
      item,
    ])
  );
  const removed = useQuery({
    ...removedSubmissionsQuery(assignment.id),
    // Only instructors see what was removed.
    enabled: instructor,
  });
  const { show } = submissionsRoute.useSearch();
  const [filter, setFilter] = useState<Filter>(() =>
    loaded.submissions.length === 0 && loaded.students?.length
      ? 'missing'
      : (show ?? 'all')
  );
  const [kept, setKept] = useState<number[]>([]);
  const [keptStudents, setKeptStudents] = useState<string[]>([]);
  const [text, setText] = useState('');
  const search = useDeferredValue(searchable(text));
  const [adding, setAdding] = useState(false);
  const [matching, setMatching] = useState(false);
  const [notice, setNotice] = useState('');
  const [error, setError] = useState('');

  const items = query.data;
  const students = useMemo(
    () => (roster.data ?? []).toSorted(byName),
    [roster.data]
  );
  const bySid = new Map(students.map((student) => [student.sid, student]));
  const holders = new Map<string, number[]>();
  for (const item of items) {
    if (item.student_id)
      holders.set(item.student_id, [
        ...(holders.get(item.student_id) ?? []),
        item.id,
      ]);
  }
  const rows: Row[] = items.map((submission) => {
    const others = (holders.get(submission.student_id) ?? []).filter(
      (id) => id !== submission.id
    );
    const problem: Problem | null = !submission.student_name.trim()
      ? { kind: 'unnamed' }
      : others.length
        ? { kind: 'duplicate', others }
        : students.length && !bySid.has(submission.student_id)
          ? { kind: 'off-roster' }
          : submission.read_from_page
            ? { kind: 'read' }
            : null;
    return { submission, problem };
  });
  const missing = students.filter((student) => !holders.has(student.sid));
  const unnamed = rows.filter((row) => row.problem?.kind === 'unnamed').length;
  const counts = {
    all: rows.length,
    attention: rows.filter((row) => row.problem).length,
    automatic: rows.filter(isMatched).length,
    missing: missing.length,
    late: rows.filter((row) => row.submission.late).length,
  };
  const inFilter = (row: Row) =>
    filter === 'all' ||
    // A row just changed stays in view until another filter is chosen.
    kept.includes(row.submission.id) ||
    (filter === 'attention'
      ? row.problem !== null
      : filter === 'late'
        ? row.submission.late
        : isMatched(row));
  const found = (...fields: string[]) =>
    !search || fields.some((field) => searchable(field).includes(search));
  const shownRows =
    filter === 'missing'
      ? []
      : rows.filter(
          (row) =>
            inFilter(row) &&
            found(
              row.submission.student_name,
              row.submission.student_id,
              `#${row.submission.id}`
            )
        );
  // Papers with another problem are settled one by one.
  const confirmable = shownRows.filter(
    (row) => !row.problem && unconfirmed(row.submission)
  );
  const shownMissing =
    filter === 'missing'
      ? students.filter(
          (student) =>
            (!holders.has(student.sid) || keptStudents.includes(student.sid)) &&
            found(studentName(student), student.sid)
        )
      : [];
  const drawnRows = useRowsInTwoSteps(shownRows, 'submissions-list');
  const uploadable = filter === 'missing';
  // Instructors add papers from here, so they are told while one is made.
  const scans = useQuery({
    ...scansQuery(assignment.id),
    enabled: uploadable || instructor,
  });
  const outline = useQuery({
    ...outlineQuery(assignment.id),
    enabled: uploadable,
  });
  const uploads = studentUploads(scans.data?.batches ?? []);
  const byId = new Map(rows.map((row) => [row.submission.id, row]));
  // Submissions a scan has made that the list does not have yet.
  const unpublished = (scans.data?.batches ?? [])
    .flatMap((batch) => (batch.status === 'removed' ? [] : batch.groups))
    .flatMap(({ submission_id }) =>
      submission_id !== null && !byId.has(submission_id) ? [submission_id] : []
    )
    .join();
  useEffect(() => {
    if (unpublished)
      void client.invalidateQueries({
        queryKey: submissionsQuery(assignment.id).queryKey,
      });
  }, [unpublished, client, assignment.id]);
  const shownIds = new Set<number>();
  const missingRows = shownMissing.map((student) => {
    const latest = uploads.get(student.sid);
    const uploaded =
      latest?.group.submission_id != null
        ? byId.get(latest.group.submission_id)
        : undefined;
    const kept = !keptStudents.includes(student.sid)
      ? undefined
      : latest
        ? uploaded
        : rows.find((item) => item.submission.student_id === student.sid);
    const row = kept && !shownIds.has(kept.submission.id) ? kept : undefined;
    if (row) shownIds.add(row.submission.id);
    const upload = uploaded ? undefined : latest;
    return {
      student,
      row,
      upload,
      missing:
        !holders.has(student.sid) || upload?.group.submission_id === null,
    };
  });
  const [refreshTitle, refreshError] = query.error
    ? ['Could not refresh submissions', query.error]
    : roster.error
      ? ['Could not refresh the roster', roster.error]
      : scans.error
        ? ['Could not check uploads', scans.error]
        : outline.error
          ? ['Could not load the outline', outline.error]
          : [undefined, null];
  // Single papers still on their way. Under No submission, a named student's
  // row already says so itself.
  const pending = pendingPapers(scans.data?.batches ?? []).filter(
    ({ group }) => filter !== 'missing' || !group.student
  );
  const nothingYet = items.length === 0 && students.length === 0;
  const addButton = (variant: 'default' | 'outline') => (
    <Button variant={variant} onClick={() => setAdding(true)}>
      <Plus aria-hidden="true" />
      Add submission
    </Button>
  );
  const versions = new Set(items.map((item) => item.version).filter(Boolean));
  const hasVersions = versions.size > 1;

  async function match() {
    setMatching(true);
    setError('');
    setNotice('');
    try {
      const result = await matchRoster(assignment.id);
      await client.invalidateQueries({
        queryKey: submissionsQuery(assignment.id).queryKey,
      });
      setNotice(
        [
          `Matched ${result.matched} ${result.matched === 1 ? 'submission' : 'submissions'}`,
          result.ambiguous > 0 && `${result.ambiguous} need you to pick`,
          result.unmatched > 0 && `${result.unmatched} not found`,
        ]
          .filter(Boolean)
          .join(' · ')
      );
    } catch (cause) {
      setError(errorMessage(cause, 'Could not match names. Try again.'));
    } finally {
      setMatching(false);
    }
  }

  function keep(submissionId: number) {
    if (filter !== 'all')
      setKept((current) =>
        current.includes(submissionId) ? current : [...current, submissionId]
      );
  }

  return (
    <>
      <PageHeading
        title="Submissions"
        actions={
          (items.length > 0 || (instructor && !nothingYet)) && (
            <div className="flex flex-wrap items-center justify-end gap-x-4 gap-y-2">
              <p role="status" className="text-sm text-muted-foreground">
                {notice}
              </p>
              {items.length > 0 && <ReadAnswers assignmentId={assignment.id} />}
              {/* One group, so the buttons wrap together. */}
              <div className="flex flex-wrap items-center justify-end gap-x-4 gap-y-2">
                {instructor && addButton(items.length ? 'outline' : 'default')}
                {unnamed > 0 && (
                  <Button
                    variant="outline"
                    disabled={matching}
                    onClick={() => void match()}
                  >
                    {matching ? (
                      <LoaderCircle
                        className="motion-safe:animate-spin"
                        aria-hidden="true"
                      />
                    ) : (
                      <UserCheck aria-hidden="true" />
                    )}
                    {matching ? 'Matching…' : 'Match to roster'}
                  </Button>
                )}
                {items.length > 0 && (
                  <Button
                    render={
                      <Link
                        to="/assignments/$assignmentId/grade"
                        params={{ assignmentId: assignment.id }}
                      />
                    }
                  >
                    Start grading
                    <ArrowRight aria-hidden="true" />
                  </Button>
                )}
              </div>
            </div>
          )
        }
      />
      {(refreshError || error) && (
        <ErrorAlert
          className="mb-4"
          title={error ? undefined : refreshTitle}
          error={error || refreshError}
        />
      )}
      {instructor && <StudentSuggestions assignmentId={assignment.id} />}
      <PendingPapers assignmentId={assignment.id} items={pending} />
      {instructor && (
        <AddSubmissionDialog
          assignmentId={assignment.id}
          students={students}
          submissions={items}
          open={adding}
          onOpenChange={setAdding}
          onAdded={() => {
            // Show the whole list, so the new row is seen when it arrives.
            setFilter('all');
            setText('');
          }}
        />
      )}
      {nothingYet ? (
        <Empty className="border py-16">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <FileUp />
            </EmptyMedia>
            <EmptyTitle>No submissions yet</EmptyTitle>
            <EmptyDescription>
              {instructor
                ? 'Upload and split a class scan, or add one student’s paper. '
                : 'Upload and split scans first. '}
              Each submission then shows the name its student wrote, matched to
              the roster when one is set up.
            </EmptyDescription>
          </EmptyHeader>
          <EmptyContent className="flex-row flex-wrap justify-center">
            {instructor && addButton('default')}
            <Button
              variant={instructor ? 'outline' : 'default'}
              render={
                <Link
                  to="/assignments/$assignmentId/scans"
                  params={{ assignmentId: assignment.id }}
                />
              }
            >
              Go to scans
            </Button>
          </EmptyContent>
        </Empty>
      ) : (
        <section
          aria-label="Submissions"
          className="@container flex min-h-0 flex-1 flex-col gap-3"
        >
          <div className="flex flex-wrap items-center gap-2">
            <FilterTabs
              label="Show"
              value={filter}
              onChange={(next) => {
                setFilter(next);
                setKept([]);
                setKeptStudents([]);
              }}
              options={[
                { value: 'all', label: 'All', count: counts.all },
                {
                  value: 'attention',
                  label: 'Needs attention',
                  count: counts.attention,
                },
                ...(students.length > 0 || counts.automatic > 0
                  ? [
                      {
                        value: 'automatic' as const,
                        label: 'Matched automatically',
                        count: counts.automatic,
                      },
                    ]
                  : []),
                ...(students.length > 0
                  ? [
                      {
                        value: 'missing' as const,
                        label: 'No submission',
                        count: counts.missing,
                      },
                    ]
                  : []),
                ...(counts.late > 0 || filter === 'late'
                  ? [
                      {
                        value: 'late' as const,
                        label: 'Late',
                        count: counts.late,
                      },
                    ]
                  : []),
              ]}
            />
            {filter === 'automatic' && confirmable.length > 1 && (
              <ConfirmMatches
                assignmentId={assignment.id}
                submissions={confirmable.map((row) => row.submission)}
                label={`Confirm ${confirmable.length} matches`}
              />
            )}
            <FilterField
              label="Filter by name or SID"
              value={text}
              onChange={setText}
              className="sm:w-full @4xl:ms-auto @4xl:w-64"
            />
          </div>

          <PeopleTable
            scrollId="submissions-list"
            aria-label="Submissions"
            columns={
              hasVersions
                ? 'grid-cols-1 @xl:grid-cols-[auto_minmax(12rem,1fr)_auto] @2xl:grid-cols-[auto_auto_minmax(12rem,1fr)_auto_auto] @3xl:grid-cols-[auto_auto_minmax(12rem,1fr)_auto_auto_auto]'
                : 'grid-cols-1 @xl:grid-cols-[auto_minmax(12rem,1fr)_auto] @2xl:grid-cols-[auto_auto_minmax(12rem,1fr)_auto_auto]'
            }
            headerClassName="@max-xl:sr-only"
            header={
              <>
                <PeopleHead className="hidden @2xl:flex">#</PeopleHead>
                <PeopleHead>Written on the page</PeopleHead>
                <PeopleHead>Student</PeopleHead>
                {hasVersions && (
                  <PeopleHead className="hidden @3xl:flex">Version</PeopleHead>
                )}
                <PeopleHead className="hidden justify-end @2xl:flex">
                  Graded
                </PeopleHead>
                <PeopleHead>
                  <span className="sr-only">Actions</span>
                  <span
                    aria-hidden="true"
                    className={cn(
                      'block',
                      instructor ? 'w-43 @4xl:w-58' : 'w-33'
                    )}
                  />
                </PeopleHead>
              </>
            }
          >
            {drawnRows.map((row) => (
              <SubmissionRow
                key={row.submission.id}
                assignmentId={assignment.id}
                row={row}
                roster={students}
                holders={holders}
                hasVersions={hasVersions}
                instructor={instructor}
                suggestOnly={suggestOnly}
                suggested={suggested.get(row.submission.id)}
                onEdit={() => keep(row.submission.id)}
                onError={setError}
              />
            ))}
            {missingRows.map(({ student, row, missing, upload }) => {
              return (
                <Fragment key={student.id}>
                  {row && (
                    <SubmissionRow
                      assignmentId={assignment.id}
                      row={row}
                      roster={students}
                      holders={holders}
                      hasVersions={hasVersions}
                      instructor={instructor}
                      suggestOnly={suggestOnly}
                      suggested={suggested.get(row.submission.id)}
                      onEdit={() => keep(row.submission.id)}
                      onError={setError}
                    />
                  )}
                  {missing && (
                    <MissingRow
                      assignmentId={assignment.id}
                      student={student}
                      hasVersions={hasVersions}
                      versions={
                        uploadable ? outline.data?.versions_with_regions : null
                      }
                      upload={upload}
                      onUploaded={() =>
                        setKeptStudents((current) => [...current, student.sid])
                      }
                    />
                  )}
                </Fragment>
              );
            })}
            {shownRows.length === 0 &&
              shownMissing.length === 0 &&
              (items.length === 0 && filter !== 'missing' ? (
                <TableEmpty
                  icon={<FileUp />}
                  title="No submissions yet"
                  description={
                    instructor
                      ? 'Upload a class scan on the Scans page, or add one student’s paper with Add submission.'
                      : 'Upload a class scan on the Scans page.'
                  }
                  action={
                    <Button
                      variant="outline"
                      onClick={() => setFilter('missing')}
                    >
                      Show students without a submission
                    </Button>
                  }
                />
              ) : search ? (
                <TableEmpty
                  icon={<SearchX />}
                  title={`Nothing matches “${text.trim()}”`}
                  description="Search by a student's name, student ID, or submission number."
                  action={
                    <Button variant="outline" onClick={() => setText('')}>
                      Clear search
                    </Button>
                  }
                />
              ) : (
                <TableEmpty
                  icon={<CircleCheck />}
                  title={
                    filter === 'missing'
                      ? 'Every student on the roster has a submission'
                      : filter === 'automatic'
                        ? 'No automatic match is waiting for you'
                        : filter === 'late'
                          ? 'No submission is marked late'
                          : 'Every submission has a student'
                  }
                  action={
                    <Button variant="outline" onClick={() => setFilter('all')}>
                      Show all submissions
                    </Button>
                  }
                />
              ))}
          </PeopleTable>
        </section>
      )}
      <RemovedList assignmentId={assignment.id} items={removed.data} />
    </>
  );
}

/** Removed submissions that can still come back. */
function RemovedList({
  assignmentId,
  items,
}: {
  assignmentId: string;
  items: RemovedSubmission[] | undefined;
}) {
  const client = useQueryClient();
  const restore = useMutation({
    mutationFn: (id: number) => restoreSubmission(assignmentId, id),
    onSuccess: () =>
      Promise.all(
        removalInvalidations(assignmentId).map((queryKey) =>
          client.invalidateQueries({ queryKey })
        )
      ),
  });
  const restorable = (items ?? []).filter((item) => item.can_undo);
  if (!restorable.length) return null;
  return (
    <section aria-label="Removed submissions" className="mt-6 grid gap-2">
      <h2 className="text-sm font-medium">Removed submissions</h2>
      {restore.isError && <ErrorAlert error={restore.error} />}
      <ul className="divide-y border">
        {restorable.map((item) => (
          <li
            key={item.submission_id}
            className="flex items-center gap-3 px-3 py-2"
          >
            <p className="min-w-0 flex-1 text-sm">
              <span className="font-medium">
                {item.student_name || `Submission ${item.submission_id}`}
              </span>
              <span className="text-muted-foreground">
                {' '}
                · #{item.submission_id} · {item.graded} graded
                {item.from_scan && ' · its pages are back in the scan'}
              </span>
            </p>
            <Button
              variant="outline"
              disabled={restore.isPending}
              onClick={() => restore.mutate(item.submission_id)}
            >
              <Undo2 aria-hidden="true" />
              Undo
            </Button>
          </li>
        ))}
      </ul>
    </section>
  );
}

function SubmissionRow({
  assignmentId,
  row: { submission, problem },
  roster,
  holders,
  hasVersions,
  instructor,
  suggestOnly,
  suggested,
  onEdit,
  onError,
}: {
  assignmentId: string;
  row: Row;
  roster: Student[];
  holders: Map<string, number[]>;
  hasVersions: boolean;
  /** Instructors mark a paper late and remove it. */
  instructor: boolean;
  /** This person suggests another student instead of choosing one. */
  suggestOnly: boolean;
  /** What they suggested for this paper, while it waits. */
  suggested: StudentSuggestion | undefined;
  onEdit: () => void;
  onError: (message: string) => void;
}) {
  const scores = Object.values(submission.question_scores);
  const graded = scores.filter((score) => score !== null).length;
  return (
    <PeopleRow>
      <PeopleCell className="hidden text-muted-foreground tabular-nums @2xl:block">
        {submission.id}
      </PeopleCell>
      <PeopleCell className="py-2">
        <Handwriting submission={submission} />
      </PeopleCell>
      <PeopleCell>
        <StudentCell
          assignmentId={assignmentId}
          submission={submission}
          problem={problem}
          roster={roster}
          holders={holders}
          suggestOnly={suggestOnly}
          suggested={suggested}
          onEdit={onEdit}
        />
      </PeopleCell>
      {hasVersions && (
        <PeopleCell className="hidden @3xl:block">
          {submission.version ?? '—'}
        </PeopleCell>
      )}
      <PeopleCell
        className={cn(
          'hidden text-end tabular-nums @2xl:block',
          graded < scores.length && 'text-muted-foreground'
        )}
      >
        {graded} of {scores.length}
      </PeopleCell>
      {/* An instructor has four actions: two over two where the table is
          too narrow for one line. */}
      <PeopleCell
        className={cn(
          'flex items-center justify-end pb-2 @xl:pb-0',
          instructor &&
            'flex-wrap @xl:flex-col @xl:items-end @xl:justify-center @4xl:flex-row @4xl:items-center @4xl:justify-end'
        )}
      >
        <span className="me-auto text-xs text-muted-foreground tabular-nums @xl:hidden">
          #{submission.id} · {graded} of {scores.length} graded
        </span>
        <div className="flex items-center">
          <Tooltip>
            <TooltipTrigger
              render={
                <a
                  href={workspaceUrl(
                    `/api/assignments/${encodeURIComponent(assignmentId)}/submissions/${submission.id}/pdf`
                  )}
                  target="_blank"
                  rel="noreferrer"
                  aria-label={`Open the PDF of submission ${submission.id}`}
                  className={cn(
                    buttonVariants({
                      variant: 'ghost',
                      size: 'icon',
                    }),
                    'size-11'
                  )}
                />
              }
            >
              <FileText aria-hidden="true" />
            </TooltipTrigger>
            <TooltipContent>Open the PDF</TooltipContent>
          </Tooltip>
          {instructor && (
            <LateToggle
              assignmentId={assignmentId}
              submission={submission}
              onToggle={onEdit}
              onError={onError}
            />
          )}
        </div>
        <div className="flex items-center">
          <Button
            variant="ghost"
            aria-label={`Grade submission ${submission.id}`}
            render={
              <Link
                to="/assignments/$assignmentId/grade"
                params={{ assignmentId }}
                search={{ submission: submission.id }}
              />
            }
          >
            Grade
            <ArrowRight aria-hidden="true" />
          </Button>
          {instructor && (
            <RemoveSubmissionDialog
              assignmentId={assignmentId}
              submissionId={submission.id}
              label={
                submission.student_name.trim() || `submission ${submission.id}`
              }
            />
          )}
        </div>
      </PeopleCell>
    </PeopleRow>
  );
}

/** The button that sets or clears a submission's late mark. It never changes a
 * score. */
function LateToggle({
  assignmentId,
  submission,
  onToggle,
  onError,
}: {
  assignmentId: string;
  submission: Submission;
  onToggle: () => void;
  onError: (message: string) => void;
}) {
  const client = useQueryClient();
  const mark = useMutation({
    mutationFn: (late: boolean) => setLate(assignmentId, submission.id, late),
    onMutate: () => onError(''),
    onSuccess: (updated) =>
      client.setQueryData(submissionsQuery(assignmentId).queryKey, (previous) =>
        previous?.map((item) => (item.id === updated.id ? updated : item))
      ),
    onError: (cause) =>
      onError(
        errorMessage(cause, 'Could not change the late mark. Try again.')
      ),
  });
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="icon"
            aria-label={`Submission ${submission.id} was late`}
            aria-pressed={submission.late}
            disabled={mark.isPending}
            className={cn(
              'size-11',
              submission.late && 'bg-muted text-amber-700 dark:text-amber-500'
            )}
            onClick={() => {
              onToggle();
              mark.mutate(!submission.late);
            }}
          />
        }
      >
        <Clock aria-hidden="true" />
      </TooltipTrigger>
      <TooltipContent>
        {submission.late ? 'Remove the late mark' : 'Mark as late'}
      </TooltipContent>
    </Tooltip>
  );
}

type Pending = { batch: ScanBatch; group: ScanBatch['groups'][number] };

/** Single papers that were added and are not submissions yet. */
function pendingPapers(batches: ScanBatch[]): Pending[] {
  return batches
    .filter(
      (batch) =>
        batch.mode === 'individual' &&
        (scanBusy(batch) || batch.status === 'failed')
    )
    .flatMap((batch) =>
      batch.groups
        .filter(
          (group) =>
            group.submission_id === null && group.removed_submission === null
        )
        .map((group) => ({ batch, group }))
    );
}

/** What is being made into submissions, and what could not be. */
function PendingPapers({
  assignmentId,
  items,
}: {
  assignmentId: string;
  items: Pending[];
}) {
  const working = items.filter(({ batch }) => scanBusy(batch));
  const failed = items.filter(({ batch }) => batch.status === 'failed');
  if (!items.length) return null;
  const [first] = working;
  return (
    <div className="mb-3 grid gap-2 border px-3 py-2 text-sm">
      {first && (
        <p role="status" className="flex items-center gap-2">
          <LoaderCircle
            className="size-4 shrink-0 motion-safe:animate-spin"
            aria-hidden="true"
          />
          {working.length > 1
            ? `Processing ${working.length} added submissions…`
            : first.group.student
              ? `Processing the submission for ${first.group.student.name}…`
              : `Processing ${first.batch.filename}…`}
        </p>
      )}
      {failed.map(({ batch, group }) => (
        <div key={group.key} className="flex flex-wrap items-center gap-2">
          <p role="alert" className="min-w-0 flex-1 text-destructive">
            {batch.filename} could not be added. {group.error || batch.message}
          </p>
          <Button
            variant="ghost"
            render={
              <Link
                to="/assignments/$assignmentId/scans"
                params={{ assignmentId }}
              />
            }
          >
            Open scans
            <ArrowRight aria-hidden="true" />
          </Button>
        </div>
      ))}
    </div>
  );
}

function MissingRow({
  assignmentId,
  student,
  hasVersions,
  versions,
  upload: pending,
  onUploaded,
}: {
  assignmentId: string;
  student: Student;
  hasVersions: boolean;
  versions: string[] | null | undefined;
  upload: StudentUpload | undefined;
  onUploaded: () => void;
}) {
  const client = useQueryClient();
  const input = useRef<HTMLInputElement>(null);
  const version = useRef('');
  const [uploading, setUploading] = useState(false);
  const [error, setError] = useState('');
  const name = studentName(student);
  const failed =
    pending?.group.submission_id === null && pending.batch.status === 'failed'
      ? pending.group.error || pending.batch.message
      : '';
  const busy =
    uploading ||
    (pending !== undefined &&
      (pending.group.submission_id !== null || scanBusy(pending.batch)));

  async function upload(file: File) {
    setUploading(true);
    setError('');
    try {
      await uploadScan(assignmentId, file, undefined, {
        sid: student.sid,
        version: version.current,
      });
      onUploaded();
      await client.invalidateQueries({
        queryKey: scansQuery(assignmentId).queryKey,
      });
    } catch (cause) {
      setError(errorMessage(cause, 'Could not upload this PDF. Try again.'));
    } finally {
      setUploading(false);
    }
  }

  function choose(next: string) {
    version.current = next;
    input.current?.click();
  }

  const label = `Upload a submission for ${name}`;
  return (
    <PeopleRow>
      <PeopleCell className="hidden @2xl:block" />
      <PeopleCell className="py-2">
        <div
          className={cn(
            'grid h-[4.625rem] w-full max-w-72 place-items-center border border-dashed px-2 text-center text-xs @xl:w-40 @4xl:w-56',
            error || failed ? 'text-destructive' : 'text-muted-foreground'
          )}
        >
          <span
            role={error || failed ? 'alert' : undefined}
            className="line-clamp-3"
          >
            {error || failed || 'No submission'}
          </span>
        </div>
      </PeopleCell>
      <PeopleCell className="grid">
        <span className="truncate font-medium">{name}</span>
        <span className="text-xs text-muted-foreground tabular-nums">
          {student.sid}
        </span>
      </PeopleCell>
      {hasVersions && <PeopleCell className="hidden @3xl:block" />}
      <PeopleCell className="hidden @2xl:block" />
      <PeopleCell className="flex items-center justify-end pb-2 @xl:pb-0">
        <input
          ref={input}
          type="file"
          accept="application/pdf,.pdf"
          hidden
          onChange={(event) => {
            const file = event.target.files?.[0];
            event.target.value = '';
            if (file) void upload(file);
          }}
        />
        {busy ? (
          <span
            role="status"
            className="flex min-h-11 items-center gap-2 px-2.5 text-sm text-muted-foreground"
          >
            <LoaderCircle
              className="size-4 motion-safe:animate-spin"
              aria-hidden="true"
            />
            {uploading ? 'Uploading…' : 'Processing…'}
          </span>
        ) : failed ? (
          <Button
            variant="ghost"
            render={
              <Link
                to="/assignments/$assignmentId/scans"
                params={{ assignmentId }}
              />
            }
          >
            Open scans
            <ArrowRight aria-hidden="true" />
          </Button>
        ) : versions === null ? null : versions?.length === 0 ? (
          <Button
            variant="ghost"
            render={
              <Link
                to="/assignments/$assignmentId/outline"
                params={{ assignmentId }}
              />
            }
          >
            Draw the outline
            <ArrowRight aria-hidden="true" />
          </Button>
        ) : versions && versions.length > 1 ? (
          <DropdownMenu>
            <DropdownMenuTrigger
              render={<Button variant="ghost" aria-label={label} />}
            >
              <FileUp aria-hidden="true" />
              Upload
              <ChevronDown aria-hidden="true" />
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-44">
              <DropdownMenuGroup>
                <DropdownMenuLabel>Version taken</DropdownMenuLabel>
                {versions.map((item) => (
                  <DropdownMenuItem key={item} onClick={() => choose(item)}>
                    Version {item}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuGroup>
            </DropdownMenuContent>
          </DropdownMenu>
        ) : (
          <Button
            variant="ghost"
            aria-label={label}
            disabled={!versions?.length}
            onClick={() => choose(versions?.[0] ?? '')}
          >
            <FileUp aria-hidden="true" />
            Upload
          </Button>
        )}
      </PeopleCell>
    </PeopleRow>
  );
}

function Handwriting({ submission }: { submission: Submission }) {
  const crops = [
    { url: submission.name_image_url, label: 'Name' },
    { url: submission.id_image_url, label: 'Student ID' },
  ].filter((crop): crop is { url: string; label: string } => !!crop.url);
  if (crops.length === 0) {
    return (
      <div className="grid h-[4.625rem] w-full max-w-72 place-items-center border border-dashed px-2 text-center text-xs text-muted-foreground @xl:w-40 @4xl:w-56">
        {submission.own_paper
          ? 'No name marked on this paper'
          : 'The outline has no name box'}
      </div>
    );
  }
  return (
    <Popover>
      <PopoverTrigger
        render={
          <button
            type="button"
            aria-label={`Enlarge what submission ${submission.id} wrote`}
            className="block w-full max-w-72 cursor-zoom-in divide-y divide-neutral-200 border bg-white outline-none focus-visible:ring-2 focus-visible:ring-ring @xl:w-40 @4xl:w-56"
          />
        }
      >
        {crops.map((crop) => (
          <img
            key={crop.label}
            src={workspaceUrl(crop.url)}
            alt=""
            // A class has two pictures per paper, so only the rows near the
            // screen are fetched; the fixed height keeps the rows still.
            loading="lazy"
            decoding="async"
            className="h-9 w-full object-contain object-left"
          />
        ))}
      </PopoverTrigger>
      <PopoverContent
        align="start"
        side="bottom"
        className="w-[36rem] divide-y divide-neutral-200 bg-white p-0"
      >
        {crops.map((crop) => (
          <img
            key={crop.label}
            src={workspaceUrl(crop.url)}
            alt={`${crop.label} written on submission ${submission.id}`}
            className="max-h-48 w-full object-contain object-left"
          />
        ))}
      </PopoverContent>
    </Popover>
  );
}

function StudentCell({
  assignmentId,
  submission,
  problem,
  roster,
  holders,
  suggestOnly,
  suggested,
  onEdit,
}: {
  assignmentId: string;
  submission: Submission;
  problem: Problem | null;
  roster: Student[];
  holders: Map<string, number[]>;
  suggestOnly: boolean;
  suggested: StudentSuggestion | undefined;
  onEdit: () => void;
}) {
  const client = useQueryClient();
  const [draft, setDraft] = useState<Identity | null>(null);
  const [error, setError] = useState('');
  const [picking, setPicking] = useState(false);
  const [entering, setEntering] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const queue = useRef(Promise.resolve());
  const shown = draft ?? submission;
  const selected = roster.find((student) => student.sid === shown.student_id);
  const name = shown.student_name.trim();
  // A paper without a student is filled in directly, by anyone.
  const suggesting = suggestOnly && Boolean(name || shown.student_id);

  /** Send a suggestion; the paper keeps the student it has. */
  async function suggest(identity: Identity, reason: string) {
    await suggestStudent(assignmentId, submission.id, { ...identity, reason });
    await client.invalidateQueries({
      queryKey: studentSuggestionsQuery(assignmentId).queryKey,
    });
  }

  function save(identity: Identity) {
    setDraft(identity);
    setError('');
    onEdit();
    queue.current = queue.current.then(async () => {
      try {
        const updated = await setStudent(assignmentId, submission.id, identity);
        client.setQueryData(
          submissionsQuery(assignmentId).queryKey,
          (previous) =>
            previous?.map((item) => (item.id === updated.id ? updated : item))
        );
        void client.invalidateQueries({
          queryKey: ['assignments', assignmentId, 'canvas', 'grades'],
        });
      } catch (cause) {
        setError(errorMessage(cause, 'Could not save. Try again.'));
        // It may have been refused because the paper got a student meanwhile.
        void client.invalidateQueries({
          queryKey: submissionsQuery(assignmentId).queryKey,
        });
      } finally {
        setDraft((current) => (current === identity ? null : current));
      }
    });
  }

  const label = (
    <>
      <span className="grid min-w-0 flex-1 text-start">
        {name ? (
          <>
            <span className="truncate font-medium" title={name}>
              {name}
            </span>
            <span className="truncate text-xs text-muted-foreground tabular-nums">
              {shown.student_id || 'No student ID'}
            </span>
          </>
        ) : (
          <span className="text-muted-foreground">
            {roster.length ? 'Choose a student' : 'Enter a name'}
          </span>
        )}
      </span>
      {draft && (
        <LoaderCircle
          className="text-muted-foreground motion-safe:animate-spin"
          aria-label="Saving"
        />
      )}
    </>
  );
  const buttonClass = cn(
    '-ms-2 h-auto min-h-11 w-full max-w-80 justify-between gap-2 px-2 py-1 font-normal',
    !name && 'ms-0 border-dashed'
  );
  const form = (
    <PopoverContent
      align="start"
      side="bottom"
      anchor={button}
      finalFocus={button}
      className="w-72"
    >
      {suggesting ? (
        <SuggestForm
          submissionId={submission.id}
          current={name || shown.student_id}
          suggested={suggested}
          onCancel={() => setEntering(false)}
          onSuggest={async (identity, reason) => {
            await suggest(identity, reason);
            setEntering(false);
          }}
        />
      ) : (
        <NameForm
          submissionId={submission.id}
          initial={shown}
          onCancel={() => setEntering(false)}
          onSave={(identity) => {
            setEntering(false);
            save(identity);
          }}
        />
      )}
    </PopoverContent>
  );

  return (
    <div className="grid justify-items-start gap-0.5">
      {roster.length && !suggesting ? (
        <>
          <StudentPicker
            open={picking}
            onOpenChange={setPicking}
            submission={submission}
            selected={selected ?? null}
            roster={roster}
            holders={holders}
            onPick={(student) =>
              save({
                student_name: studentName(student),
                student_id: student.sid,
              })
            }
            onEnterName={() => {
              setPicking(false);
              setEntering(true);
            }}
            trigger={
              <Button
                ref={button}
                variant={name ? 'ghost' : 'outline'}
                className={buttonClass}
              />
            }
          >
            {label}
          </StudentPicker>
          <Popover open={entering} onOpenChange={setEntering}>
            {form}
          </Popover>
        </>
      ) : (
        <Popover open={entering} onOpenChange={setEntering}>
          <PopoverTrigger
            render={
              <Button
                ref={button}
                variant={name ? 'ghost' : 'outline'}
                aria-label={`Student for submission ${submission.id}${name ? `: ${name}` : ''}`}
                className={buttonClass}
              />
            }
          >
            {label}
            <PenLine aria-hidden="true" className="text-muted-foreground" />
          </PopoverTrigger>
          {form}
        </Popover>
      )}
      {error ? (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      ) : (
        !draft && (
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            {submission.late && (
              <span className="border border-amber-600/60 px-1.5 text-xs font-medium text-amber-700 dark:text-amber-500">
                Late
              </span>
            )}
            <StatusLine submission={submission} problem={problem} />
            {suggested && (
              <p className="text-xs text-muted-foreground">
                You suggested {suggested.student_name}. An instructor decides.
              </p>
            )}
            <OwnPaperNote assignmentId={assignmentId} submission={submission} />
            {unconfirmed(submission) &&
              (!problem || problem.kind === 'read') && (
                <ConfirmMatches
                  assignmentId={assignmentId}
                  submissions={[submission]}
                  label="Confirm"
                  className="h-6 px-2 text-xs"
                  onConfirm={onEdit}
                />
              )}
          </div>
        )
      )}
    </div>
  );
}

/** Says that the student wrote on their own paper, with a link to mark where
 * the answers are while nobody has. */
function OwnPaperNote({
  assignmentId,
  submission,
}: {
  assignmentId: string;
  submission: Submission;
}) {
  if (submission.own_paper === 'checked')
    return <p className="text-xs text-muted-foreground">Own paper</p>;
  if (submission.own_paper !== 'unchecked') return null;
  return (
    <Link
      to="/assignments/$assignmentId/grade"
      params={{ assignmentId }}
      search={{ submission: submission.id }}
      title="This paper does not look like the printed assignment. Open it to mark where the answers are."
      className="flex items-center gap-1 text-xs text-amber-700 underline-offset-4 hover:underline dark:text-amber-500"
    >
      <TriangleAlert aria-hidden="true" className="size-3.5" />
      Own paper?
    </Link>
  );
}

function StatusLine({
  submission,
  problem,
}: {
  submission: Submission;
  problem: Problem | null;
}) {
  const warning = 'text-amber-700 dark:text-amber-500';
  if (problem?.kind === 'duplicate')
    return (
      <p className={cn('flex items-center gap-1 text-xs', warning)}>
        <TriangleAlert aria-hidden="true" className="size-3.5" />
        Same student as {problem.others.map((id) => `#${id}`).join(', ')}
      </p>
    );
  if (problem?.kind === 'off-roster')
    return (
      <p className={cn('flex items-center gap-1 text-xs', warning)}>
        <TriangleAlert aria-hidden="true" className="size-3.5" />
        Not on the roster
      </p>
    );
  if (problem?.kind === 'read')
    return (
      <p className={cn('flex items-center gap-1 text-xs', warning)}>
        <TriangleAlert aria-hidden="true" className="size-3.5" />
        Read from the page, please check
      </p>
    );
  if (problem?.kind === 'unnamed' && submission.candidates.length > 0)
    return (
      <p className="text-xs text-muted-foreground">
        {submission.candidates.length} close matches on the roster
      </p>
    );
  if (submission.match_percent !== null && !submission.read_from_page)
    return (
      <p className="flex items-center gap-1 text-xs text-muted-foreground">
        <Check aria-hidden="true" className="size-3.5" />
        Matched automatically · {Math.round(submission.match_percent)}%
      </p>
    );
  return null;
}

function StudentPicker({
  open,
  onOpenChange,
  submission,
  selected,
  roster,
  holders,
  onPick,
  onEnterName,
  trigger,
  children,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  submission: Submission;
  selected: Student | null;
  roster: Student[];
  holders: Map<string, number[]>;
  onPick: (student: Student) => void;
  onEnterName: () => void;
  trigger: React.ReactElement;
  children: React.ReactNode;
}) {
  const close = new Set(submission.candidates.map((item) => item.student_id));
  const others = roster.filter((student) => student.id !== selected?.id);
  const groups = [
    { value: 'Current', items: selected ? [selected] : [] },
    {
      value: 'Close matches',
      items: others.filter((student) => close.has(student.sid)),
    },
    {
      value: 'No submission yet',
      items: others.filter(
        (student) => !close.has(student.sid) && !holders.has(student.sid)
      ),
    },
    {
      value: 'On other submissions',
      items: others.filter(
        (student) => !close.has(student.sid) && holders.has(student.sid)
      ),
    },
  ].filter((group) => group.items.length > 0);

  return (
    <Combobox
      open={open}
      onOpenChange={onOpenChange}
      items={groups}
      value={selected}
      itemToStringLabel={studentName}
      isItemEqualToValue={(item: Student, value: Student) =>
        item.id === value.id
      }
      filter={(student: Student, query: string) => {
        const text = searchable(query);
        return (
          !text ||
          searchable(studentName(student)).includes(text) ||
          searchable(student.sid).includes(text)
        );
      }}
      onValueChange={(student: Student | null) => {
        if (student && student.id !== selected?.id) onPick(student);
      }}
    >
      <ComboboxTrigger
        aria-label={`Student for submission ${submission.id}${selected ? `: ${studentName(selected)}` : ''}`}
        render={trigger}
      >
        {children}
      </ComboboxTrigger>
      <ComboboxContent className="min-w-80">
        <ComboboxInput
          showTrigger={false}
          placeholder="Search by name or SID"
        />
        <ComboboxEmpty>No one on the roster matches.</ComboboxEmpty>
        <ComboboxList>
          {(group: { value: string; items: Student[] }) => (
            <ComboboxGroup key={group.value} items={group.items}>
              <ComboboxLabel>{group.value}</ComboboxLabel>
              <ComboboxCollection>
                {(student: Student) => {
                  const owners = (holders.get(student.sid) ?? []).filter(
                    (id) => id !== submission.id
                  );
                  return (
                    <ComboboxItem key={student.id} value={student}>
                      <span className="min-w-0 truncate">
                        {studentName(student)}
                      </span>
                      <span className="ms-auto shrink-0 text-muted-foreground tabular-nums">
                        {student.sid}
                        {owners.length > 0 &&
                          ` · on ${owners.map((id) => `#${id}`).join(', ')}`}
                      </span>
                    </ComboboxItem>
                  );
                }}
              </ComboboxCollection>
            </ComboboxGroup>
          )}
        </ComboboxList>
        <div className="border-t p-1">
          <Button
            variant="ghost"
            size="sm"
            className="w-full justify-start text-xs font-normal"
            onClick={onEnterName}
          >
            <PenLine aria-hidden="true" />
            Enter a name that isn't on the roster
          </Button>
        </div>
      </ComboboxContent>
    </Combobox>
  );
}

function NameForm({
  submissionId,
  initial,
  onSave,
  onCancel,
}: {
  submissionId: number;
  initial: Identity;
  onSave: (identity: Identity) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(initial.student_name);
  const [sid, setSid] = useState(initial.student_id);
  const nameId = `student-name-${submissionId}`;
  const sidId = `student-id-${submissionId}`;
  return (
    <form
      className="grid gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (name.trim())
          onSave({ student_name: name.trim(), student_id: sid.trim() });
      }}
    >
      <PopoverTitle className="font-medium">
        Student for submission {submissionId}
      </PopoverTitle>
      <div className="grid gap-1.5">
        <Label htmlFor={nameId}>Name</Label>
        <Input
          id={nameId}
          autoFocus
          autoComplete="off"
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
      </div>
      <div className="grid gap-1.5">
        <Label htmlFor={sidId}>Student ID</Label>
        <Input
          id={sidId}
          autoComplete="off"
          value={sid}
          onChange={(event) => setSid(event.target.value)}
        />
      </div>
      <div className="flex justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
        <Button type="submit" disabled={!name.trim()}>
          Save
        </Button>
      </div>
    </form>
  );
}

/** A grader's form for a paper that already has a student: who it is instead,
 * and why. It stays open with what was typed when sending fails. */
function SuggestForm({
  submissionId,
  current,
  suggested,
  onSuggest,
  onCancel,
}: {
  submissionId: number;
  current: string;
  suggested: StudentSuggestion | undefined;
  onSuggest: (identity: Identity, reason: string) => Promise<void>;
  onCancel: () => void;
}) {
  const [name, setName] = useState(suggested?.student_name ?? '');
  const [sid, setSid] = useState(suggested?.student_id ?? '');
  const [reason, setReason] = useState(suggested?.reason ?? '');
  const send = useMutation({
    mutationFn: () =>
      onSuggest(
        { student_name: name.trim(), student_id: sid.trim() },
        reason.trim()
      ),
  });
  const ready = Boolean(name.trim() && reason.trim()) && !send.isPending;
  const id = `suggest-student-${submissionId}`;
  return (
    <form
      className="grid gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (ready) send.mutate();
      }}
    >
      <PopoverTitle className="font-medium">
        Suggest another student for submission {submissionId}
      </PopoverTitle>
      <p className="text-xs text-muted-foreground">
        It stays {current}'s until an instructor approves.
      </p>
      <div className="grid gap-1.5">
        <Label htmlFor={`${id}-name`}>Name</Label>
        <Input
          id={`${id}-name`}
          autoFocus
          autoComplete="off"
          maxLength={200}
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
      </div>
      <div className="grid gap-1.5">
        <Label htmlFor={`${id}-sid`}>Student ID</Label>
        <Input
          id={`${id}-sid`}
          autoComplete="off"
          maxLength={100}
          value={sid}
          onChange={(event) => setSid(event.target.value)}
        />
      </div>
      <div className="grid gap-1.5">
        <Label htmlFor={`${id}-reason`}>Why?</Label>
        <Textarea
          id={`${id}-reason`}
          maxLength={4000}
          value={reason}
          onChange={(event) => setReason(event.target.value)}
        />
      </div>
      {send.isError && (
        <p role="alert" className="text-xs text-destructive">
          {errorMessage(send.error, 'Could not send. Try again.')}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
        <Button type="submit" disabled={!ready}>
          Suggest
        </Button>
      </div>
    </form>
  );
}
