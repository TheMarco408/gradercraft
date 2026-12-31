import { useDeferredValue, useState } from 'react';
import { useRowsInTwoSteps } from '@/hooks/use-rows-in-two-steps';
import { Link } from '@tanstack/react-router';
import { useQuery } from '@tanstack/react-query';
import {
  CircleAlert,
  CircleCheck,
  RotateCcw,
  ClipboardCheck,
  Download,
  SearchX,
} from 'lucide-react';
import { cn } from 'cn';
import {
  assignmentQAQuery,
  feedbackJobsQuery,
  submissionsQuery,
  type FeedbackJob,
  type Submission,
} from '@/api/queries';
import { needsLookQuery } from '@/api/needs-look';
import { rosterQuery, studentName, type Student } from '@/api/roster';
import { reviewRoute } from '@/router';
import { searchable } from '@/lib/search';
import { submissionIdentity } from '@/lib/submission-identity';
import { usePreferences } from '@/stores/preferences';
import { AnonymousGrading } from '@/components/anonymous-grading';
import {
  percentText,
  scoreText,
  versionColumns,
  type Column,
} from '@/lib/grade-columns';
import { gradesCsv, gradesCsvLines } from '@/lib/grades-csv';
import { unconfirmed } from '@/lib/unconfirmed';
import { GradingDoneCopies } from '@/components/grading-done-copies';
import { needsLookRows } from '@/lib/needs-look';
import { NeedsLookList } from '@/components/needs-look-list';
import { PageHeading } from '@/components/page-heading';
import { ErrorAlert } from '@/components/error-alert';
import { RegradeList } from '@/components/regrade-list';
import { CanvasExport } from '@/components/canvas-export';
import { FeedbackDownload } from '@/components/feedback-download';
import { FeedbackPdfButton } from '@/components/feedback-pdf-button';
import { FilterTabs } from '@/components/filter-tabs';
import { TableEmpty } from '@/components/table-empty';
import {
  FilterField,
  PeopleCell,
  PeopleHead,
  PeopleRow,
  PeopleTable,
  SortableHead,
} from '@/components/people-table';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from '@/components/ui/empty';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';

type SortKey = 'id' | 'student' | 'total';
type Filter = 'all' | 'graded' | 'progress' | 'missing' | 'look';
type Row = {
  submission: Submission;
  identity: ReturnType<typeof submissionIdentity>;
  own: Column[];
  scores: (number | null | undefined)[];
  complete: boolean;
  total: number;
  possible: number;
};

// The answer key parser rejects empty version names, so '' never names one.
const ALL = '';

const collator = new Intl.Collator(undefined, { sensitivity: 'base' });

export default function ReviewPage() {
  const anonymous = usePreferences((state) => state.anonymousGrading);
  const loaded = reviewRoute.useLoaderData();
  const { assignment } = loaded;
  const submissions = useQuery({
    ...submissionsQuery(assignment.id),
    initialData: loaded.submissions,
  });
  const qa = useQuery({
    ...assignmentQAQuery(assignment.id),
    initialData: loaded.qa,
  });
  const roster = useQuery({
    ...rosterQuery,
    initialData: loaded.students ?? undefined,
    enabled: loaded.students !== null,
  });
  const jobs = useQuery(feedbackJobsQuery);
  const look = useQuery(needsLookQuery(assignment.id));
  const feedback = new Map(
    jobs.data
      ?.filter((job) => job.assignment_id === assignment.id)
      .map((job) => [job.submission_id, job])
  );
  const [text, setText] = useState('');
  const search = useDeferredValue(searchable(text));
  const [chosenFilter, setFilter] = useState<Filter>('all');
  const [sort, setSort] = useState<{ by: SortKey; descending: boolean }>({
    by: 'id',
    descending: false,
  });
  const columnsByVersion = versionColumns(qa.data.document);
  const versions = [...columnsByVersion.keys()];
  const views = versions.length > 1 ? [ALL, ...versions] : versions;
  const [chosenView, setView] = useState(views[0]);
  const view = views.includes(chosenView) ? chosenView : views[0];
  const combined = versions.length > 1 && view === ALL;
  const columns = combined ? [] : (columnsByVersion.get(view) ?? []);

  const rows: Row[] = submissions.data.map((submission) => {
    const own = columnsByVersion.get(submission.version ?? '') ?? [];
    const scores = own.map((column) => submission.question_scores[column.id]);
    const graded = scores.filter(
      (score) => score !== null && score !== undefined
    );
    return {
      submission,
      identity: submissionIdentity(submission, anonymous),
      own,
      scores,
      complete: graded.length === own.length && own.length > 0,
      total: graded.reduce<number>((sum, score) => sum + (score ?? 0), 0),
      possible: own.reduce((sum, column) => sum + column.points, 0),
    };
  });
  const versionRows = rows.filter(
    (row) =>
      combined || versions.length < 2 || (row.submission.version ?? '') === view
  );
  const sids = new Set(rows.map((row) => row.submission.student_id));
  const missing = (roster.data ?? [])
    .filter((student) => !sids.has(student.sid))
    .toSorted((a, b) => collator.compare(studentName(a), studentName(b)));
  const showMissing = combined || versions.length < 2;
  const filter =
    chosenFilter === 'missing' && (anonymous || !showMissing)
      ? 'all'
      : chosenFilter;
  const complete = versionRows.filter((row) => row.complete);
  const average = complete.length
    ? complete.reduce((sum, row) => sum + row.total / (row.possible || 1), 0) /
      complete.length
    : null;

  const found = (...fields: string[]) =>
    !search || fields.some((field) => searchable(field).includes(search));
  const shownRows =
    filter === 'missing' || filter === 'look'
      ? []
      : versionRows
          .filter(
            (row) =>
              (filter === 'all' ||
                (filter === 'graded' ? row.complete : !row.complete)) &&
              found(
                row.identity.name,
                row.identity.sid,
                `#${row.submission.id}`
              )
          )
          .toSorted((a, b) => {
            const order =
              sort.by === 'student' && !anonymous
                ? collator.compare(a.identity.name, b.identity.name)
                : sort.by === 'total'
                  ? a.total / (a.possible || 1) - b.total / (b.possible || 1)
                  : a.submission.id - b.submission.id;
            return sort.descending ? -order : order;
          });
  const drawnRows = useRowsInTwoSteps(shownRows, 'review-list');
  const shownMissing =
    anonymous || filter !== 'missing'
      ? []
      : sort.by === 'student' && sort.descending
        ? missing
            .filter((student) => found(studentName(student), student.sid))
            .toReversed()
        : missing.filter((student) => found(studentName(student), student.sid));

  // The list follows the chosen version. Students without a paper have no
  // version, so they show only where the No submission filter does.
  const versionIds = new Set(versionRows.map((row) => row.submission.id));
  const lookEntries = (look.data ?? []).filter((entry) =>
    entry.submission_id === null
      ? showMissing
      : versionIds.has(entry.submission_id)
  );
  const lookCount = needsLookRows(lookEntries, anonymous, '').length;

  function sortBy(by: SortKey) {
    setSort((current) => ({
      by,
      descending: current.by === by ? !current.descending : by === 'total',
    }));
  }

  function sorted(by: SortKey) {
    if (sort.by !== by) return false;
    return sort.descending ? 'desc' : 'asc';
  }

  const unchecked = versionRows.filter((row) =>
    unconfirmed(row.submission)
  ).length;
  const [warnUnchecked, setWarnUnchecked] = useState(false);

  function download() {
    const lines = gradesCsvLines(
      columns,
      versionRows,
      showMissing ? missing : []
    );
    const blob = new Blob([gradesCsv(lines)], { type: 'text/csv' });
    const link = document.createElement('a');
    link.href = URL.createObjectURL(blob);
    link.download = `${assignment.title || 'grades'}${versions.length > 1 && !combined ? ` (Version ${view})` : ''}.csv`;
    link.click();
    URL.revokeObjectURL(link.href);
  }

  const template = [
    'auto',
    'minmax(12rem,1fr)',
    ...(combined ? ['auto'] : []),
    ...columns.map(() => 'minmax(3.5rem,auto)'),
    'auto',
    'auto',
  ].join(' ');

  return (
    <>
      <PageHeading
        title="Review grades"
        description={
          versionRows.length
            ? `${complete.length} of ${versionRows.length} fully graded${average === null ? '' : ` · average ${Math.round(average * 1000) / 10}%`}`
            : undefined
        }
        actions={
          <div className="flex flex-wrap gap-2">
            <AnonymousGrading />
            <RegradeList
              assignmentId={assignment.id}
              openCount={rows.reduce(
                (sum, row) => sum + (row.submission.regrades_open?.length ?? 0),
                0
              )}
              names={(id) =>
                `${anonymous ? 'Submission' : (rows.find((row) => row.submission.id === id)?.identity.name ?? 'Submission')} #${id}`
              }
            />
            {rows.length > 0 && (
              <>
                <Button
                  variant="tinted"
                  onClick={() =>
                    unchecked ? setWarnUnchecked(true) : download()
                  }
                >
                  <Download aria-hidden="true" />
                  {versions.length > 1 && !combined
                    ? `Download version ${view} CSV`
                    : 'Download CSV'}
                </Button>
                <CanvasExport
                  assignmentId={assignment.id}
                  title={assignment.title || 'Assignment'}
                  columnsOf={(id) =>
                    rows.find((row) => row.submission.id === id)?.own ?? []
                  }
                />
                <FeedbackDownload
                  assignmentId={assignment.id}
                  filename={`${assignment.title || 'Assignment'}${versions.length > 1 && !combined ? ` (Version ${view})` : ''} feedback.zip`}
                  label={
                    versions.length > 1 && !combined
                      ? `Download version ${view} feedback PDFs`
                      : 'Download feedback PDFs'
                  }
                  columnsOf={(id) =>
                    rows.find((row) => row.submission.id === id)?.own ?? []
                  }
                  rows={versionRows.map((row) => ({
                    submissionId: row.submission.id,
                    name: row.identity.name,
                    complete: row.complete,
                    job: feedback.get(row.submission.id),
                  }))}
                />
              </>
            )}
          </div>
        }
      />
      <AlertDialog open={warnUnchecked} onOpenChange={setWarnUnchecked}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              {unchecked === 1
                ? '1 student is not confirmed'
                : `${unchecked} students are not confirmed`}
            </AlertDialogTitle>
            <AlertDialogDescription>
              GraderCraft matched or read{' '}
              {unchecked === 1 ? 'this name' : 'these names'} itself. The CSV
              marks {unchecked === 1 ? 'it' : 'them'} with No in the Name
              checked column. Confirm each student on the Submissions page
              first, or download now.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <Button
              variant="outline"
              render={
                <Link
                  to="/assignments/$assignmentId/submissions"
                  params={{ assignmentId: assignment.id }}
                />
              }
            >
              Check names
            </Button>
            <AlertDialogAction
              type="button"
              onClick={() => {
                setWarnUnchecked(false);
                download();
              }}
            >
              Download anyway
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
      <GradingDoneCopies assignmentId={assignment.id} className="mb-4" />
      {(submissions.isError || qa.isError) && (
        <ErrorAlert
          className="mb-4"
          title="Could not refresh grades. Showing the last loaded scores."
          error={submissions.error ?? qa.error}
        />
      )}
      {roster.isError && (
        <ErrorAlert
          className="mb-4"
          title="Could not refresh the roster. Students without a submission may be out of date."
          error={roster.error}
        />
      )}
      {look.isError && (
        <ErrorAlert
          className="mb-4"
          title="Could not load what needs a look."
          error={look.error}
        />
      )}
      {rows.length === 0 ? (
        <Empty className="border py-16">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <ClipboardCheck />
            </EmptyMedia>
            <EmptyTitle>Nothing to review yet</EmptyTitle>
            <EmptyDescription>
              Grades show up here once scans are split into submissions.
            </EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button
              render={
                <Link
                  to="/assignments/$assignmentId/submissions"
                  params={{ assignmentId: assignment.id }}
                />
              }
            >
              Go to submissions
            </Button>
          </EmptyContent>
        </Empty>
      ) : (
        <section
          aria-label="Grades"
          className="@container flex min-h-0 flex-1 flex-col gap-3"
        >
          <div className="flex flex-wrap items-center gap-2">
            <FilterTabs
              label="Show"
              value={filter}
              onChange={setFilter}
              options={[
                { value: 'all', label: 'All', count: versionRows.length },
                {
                  value: 'graded',
                  label: 'Fully graded',
                  count: complete.length,
                },
                {
                  value: 'progress',
                  label: 'In progress',
                  count: versionRows.length - complete.length,
                },
                // No number is shown until the list is known: a 0 would say
                // that all is well.
                ...(look.data
                  ? [
                      {
                        value: 'look' as const,
                        label: 'Needs a look',
                        count: lookCount,
                      },
                    ]
                  : []),
                ...(!anonymous && showMissing && roster.data?.length
                  ? [
                      {
                        value: 'missing' as const,
                        label: 'No submission',
                        count: missing.length,
                      },
                    ]
                  : []),
              ]}
            />
            <div className="flex min-w-0 flex-1 basis-[22rem] items-center justify-end gap-2">
              {versions.length > 1 && (
                <Select
                  value={view}
                  onValueChange={(value) => {
                    if (value === null) return;
                    setView(value);
                    if (value !== ALL && filter === 'missing') setFilter('all');
                  }}
                >
                  <SelectTrigger aria-label="Version" className="w-36 text-sm">
                    <SelectValue>
                      {view === ALL ? 'All versions' : `Version ${view}`}
                    </SelectValue>
                  </SelectTrigger>
                  <SelectContent align="start">
                    {views.map((item) => (
                      <SelectItem key={item} value={item}>
                        {item === ALL ? 'All versions' : `Version ${item}`}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
              <FilterField
                label={
                  anonymous
                    ? 'Filter by submission number'
                    : 'Filter by name or SID'
                }
                value={text}
                onChange={setText}
                className="min-w-0 flex-1 sm:w-auto @4xl:w-64 @4xl:flex-none"
              />
            </div>
          </div>

          <div className="min-h-0 flex-1 overflow-x-auto">
            {filter === 'look' ? (
              <NeedsLookList
                assignmentId={assignment.id}
                rows={needsLookRows(lookEntries, anonymous, search)}
                anonymous={anonymous}
                columnsOf={(id) =>
                  rows.find((row) => row.submission.id === id)?.own ?? []
                }
                searching={search !== ''}
              />
            ) : (
              <PeopleTable
                scrollId="review-list"
                aria-label="Grades"
                columns="h-full w-max min-w-full"
                style={{ gridTemplateColumns: template }}
                header={
                  <>
                    <SortableHead
                      label="#"
                      sorted={sorted('id')}
                      onSort={() => sortBy('id')}
                    />
                    {anonymous ? (
                      <PeopleHead>Submission</PeopleHead>
                    ) : (
                      <SortableHead
                        label="Student"
                        sorted={sorted('student')}
                        onSort={() => sortBy('student')}
                      />
                    )}
                    {combined && <PeopleHead>Version</PeopleHead>}
                    {columns.map((column) => (
                      <PeopleHead
                        key={column.id}
                        className="justify-end"
                        title={`${column.points} points`}
                      >
                        Q{column.label}
                      </PeopleHead>
                    ))}
                    <SortableHead
                      label="Total"
                      className="justify-end"
                      sorted={sorted('total')}
                      onSort={() => sortBy('total')}
                    />
                    <PeopleHead>
                      <span className="sr-only">Feedback PDF</span>
                    </PeopleHead>
                  </>
                }
              >
                {drawnRows.map((row) => (
                  <ReviewRow
                    key={row.submission.id}
                    assignmentId={assignment.id}
                    row={row}
                    feedback={feedback.get(row.submission.id)}
                    own={combined ? [] : row.own}
                    showVersion={combined}
                  />
                ))}
                {shownMissing.map((student) => (
                  <MissingRow
                    key={student.id}
                    student={student}
                    columns={columns.length}
                    showVersion={combined}
                  />
                ))}
                {shownRows.length === 0 &&
                  shownMissing.length === 0 &&
                  (search ? (
                    <TableEmpty
                      icon={<SearchX />}
                      title={`Nothing matches “${text.trim()}”`}
                      description={
                        anonymous
                          ? 'Search by submission number.'
                          : "Search by a student's name, student ID, or submission number."
                      }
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
                          : filter === 'graded'
                            ? 'No submission is fully graded yet'
                            : 'Every submission is fully graded'
                      }
                      action={
                        <Button
                          variant="outline"
                          onClick={() => setFilter('all')}
                        >
                          Show all submissions
                        </Button>
                      }
                    />
                  ))}
              </PeopleTable>
            )}
          </div>
        </section>
      )}
    </>
  );
}

function ReviewRow({
  assignmentId,
  row: { submission, identity, scores, complete, total, possible },
  feedback,
  own,
  showVersion,
}: {
  assignmentId: string;
  row: Row;
  feedback: FeedbackJob | undefined;
  own: Column[];
  showVersion: boolean;
}) {
  return (
    <PeopleRow>
      <PeopleCell className="tabular-nums">
        <Link
          to="/assignments/$assignmentId/grade"
          params={{ assignmentId }}
          search={{ submission: submission.id }}
          className="underline-offset-4 hover:underline"
        >
          {submission.id}
        </Link>
      </PeopleCell>
      <PeopleCell className="grid py-1.5">
        <Link
          to="/assignments/$assignmentId/review/$submissionId"
          params={{ assignmentId, submissionId: String(submission.id) }}
          className={cn(
            'truncate underline-offset-4 hover:underline',
            !submission.student_name && 'text-muted-foreground'
          )}
        >
          {identity.name}
        </Link>
        {identity.sid && (
          <span className="text-xs text-muted-foreground tabular-nums">
            {identity.sid}
          </span>
        )}
      </PeopleCell>
      {showVersion && <PeopleCell>{submission.version}</PeopleCell>}
      {own.map((column, index) => (
        <PeopleCell key={column.id} className="text-end tabular-nums">
          {submission.regrades_open?.includes(column.id) ? (
            <Link
              to="/assignments/$assignmentId/grade"
              params={{ assignmentId }}
              search={{ submission: submission.id, question: column.id }}
              className="inline-flex items-center gap-1 text-chart-4 underline-offset-4 hover:underline"
              title="A regrade was requested for this answer"
              aria-label={`Regrade requested for question ${column.label} of submission ${submission.id}. Score ${scoreText(scores[index])}`}
            >
              <RotateCcw className="size-3.5" aria-hidden="true" />
              {scoreText(scores[index])}
            </Link>
          ) : scores[index] === null || scores[index] === undefined ? (
            <Link
              to="/assignments/$assignmentId/grade"
              params={{ assignmentId }}
              search={{ submission: submission.id, question: column.id }}
              className="text-muted-foreground underline-offset-4 hover:underline"
              aria-label={`Grade question ${column.label} of submission ${submission.id}`}
            >
              –
            </Link>
          ) : submission.pages_changed?.includes(column.id) ||
            submission.key_changed?.includes(column.id) ? (
            <Link
              to="/assignments/$assignmentId/grade"
              params={{ assignmentId }}
              search={{ submission: submission.id, question: column.id }}
              className="inline-flex items-center gap-1 text-chart-4 underline-offset-4 hover:underline"
              title={
                submission.pages_changed?.includes(column.id)
                  ? 'A page of this paper was moved after grading: check this grade'
                  : "This question's points changed after it was graded: check this score"
              }
              aria-label={`Check question ${column.label} of submission ${submission.id}: ${
                submission.pages_changed?.includes(column.id)
                  ? 'a page was moved after grading'
                  : 'its points changed after grading'
              }. Score ${scoreText(scores[index])}`}
            >
              <CircleAlert className="size-3.5" aria-hidden="true" />
              {scoreText(scores[index])}
            </Link>
          ) : (
            scoreText(scores[index])
          )}
        </PeopleCell>
      ))}
      <PeopleCell className="py-1.5 text-end whitespace-nowrap tabular-nums">
        <span className="font-medium">{scoreText(total)}</span>
        <span className="text-muted-foreground"> / {possible}</span>
        <span className="block text-xs text-muted-foreground">
          {complete ? percentText(total, possible) : 'In progress'}
        </span>
      </PeopleCell>
      <PeopleCell className="py-0">
        <FeedbackPdfButton
          assignmentId={assignmentId}
          submissionId={submission.id}
          job={feedback}
          graded={scores.some((score) => score !== null && score !== undefined)}
        />
      </PeopleCell>
    </PeopleRow>
  );
}

function MissingRow({
  student,
  columns,
  showVersion,
}: {
  student: Student;
  columns: number;
  showVersion: boolean;
}) {
  return (
    <PeopleRow>
      <PeopleCell />
      <PeopleCell className="grid py-1.5">
        <span className="truncate">{studentName(student)}</span>
        <span className="text-xs text-muted-foreground tabular-nums">
          {student.sid}
        </span>
      </PeopleCell>
      {showVersion && <PeopleCell />}
      {Array.from({ length: columns }, (_, index) => (
        <PeopleCell key={index} />
      ))}
      <PeopleCell className="text-end text-muted-foreground">
        No submission
      </PeopleCell>
      <PeopleCell />
    </PeopleRow>
  );
}
