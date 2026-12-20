/**
 * Review grades → Needs a look: one row for each thing to check before handing
 * back, with a link to where it is fixed.
 */
import type { ReactNode } from 'react';
import { Link } from '@tanstack/react-router';
import { CircleCheck, SearchX } from 'lucide-react';
import type { NeedsLook } from '@/api/needs-look';
import type { Column } from '@/lib/grade-columns';
import { needsLookWho } from '@/lib/needs-look';
import {
  PeopleCell,
  PeopleHead,
  PeopleRow,
  PeopleTable,
} from '@/components/people-table';
import { TableEmpty } from '@/components/table-empty';

const severityText = { high: 'High', medium: 'Medium', low: 'Low' } as const;

/** Reasons about whose paper it is, which are fixed on the Submissions page. */
const aboutStudent = new Set<NeedsLook['reason']>([
  'no-student-id',
  'off-roster',
  'odd-student-id',
  'no-name',
  'identity-unsure',
  'no-paper',
]);

export function NeedsLookList({
  assignmentId,
  rows,
  anonymous,
  columnsOf,
  searching,
}: {
  assignmentId: string;
  /** From `needsLookRows`. */
  rows: NeedsLook[];
  anonymous: boolean;
  /** The questions of a paper, for the numbers printed on it. */
  columnsOf: (submissionId: number | null) => Column[];
  /** Whether a search is hiding rows. */
  searching: boolean;
}) {
  return (
    <PeopleTable
      aria-label="Needs a look"
      columns="h-full min-w-full"
      style={{
        gridTemplateColumns: 'auto minmax(10rem,1fr) minmax(14rem,2fr)',
      }}
      header={
        <>
          <PeopleHead>Priority</PeopleHead>
          <PeopleHead>{anonymous ? 'Submission' : 'Student'}</PeopleHead>
          <PeopleHead>What to check</PeopleHead>
        </>
      }
    >
      {rows.map((entry) => (
        <PeopleRow
          key={`${entry.submission_id ?? entry.student_id}-${entry.reason}-${entry.question_ids[0] ?? ''}`}
        >
          <PeopleCell
            className={
              entry.severity === 'high'
                ? 'font-medium text-chart-4'
                : 'text-muted-foreground'
            }
          >
            {severityText[entry.severity]}
          </PeopleCell>
          <PeopleCell className="grid py-1.5">
            <span className="truncate">{needsLookWho(entry, anonymous)}</span>
            {!anonymous && entry.student_id && (
              <span className="text-xs text-muted-foreground tabular-nums">
                {entry.student_id}
              </span>
            )}
          </PeopleCell>
          <PeopleCell className="py-1.5">
            <EntryLink
              assignmentId={assignmentId}
              entry={entry}
              label={`${needsLookWho(entry, anonymous)}: `}
            >
              {questionText(entry, columnsOf(entry.submission_id))}
              {entry.detail}
            </EntryLink>
          </PeopleCell>
        </PeopleRow>
      ))}
      {rows.length === 0 && (
        <TableEmpty
          icon={searching ? <SearchX /> : <CircleCheck />}
          title={
            searching ? 'Nothing matches your search' : 'Nothing needs a look'
          }
        />
      )}
    </PeopleTable>
  );
}

/** "Question 2.1: " for a row about one answer. A row about several says how
 * many itself, and its link opens the first. */
function questionText(entry: NeedsLook, columns: Column[]) {
  if (entry.question_ids.length !== 1) return '';
  const column = columns.find(({ id }) => id === entry.question_ids[0]);
  return column ? `Question ${column.label}: ` : '';
}

function EntryLink({
  assignmentId,
  entry,
  label,
  children,
}: {
  assignmentId: string;
  entry: NeedsLook;
  /** Read out before the text, so a link makes sense away from its row. */
  label: string;
  children: ReactNode;
}) {
  const className = 'underline-offset-4 hover:underline';
  const text = (
    <>
      <span className="sr-only">{label}</span>
      {children}
    </>
  );
  if (entry.submission_id === null || aboutStudent.has(entry.reason))
    return (
      <Link
        to="/assignments/$assignmentId/submissions"
        params={{ assignmentId }}
        className={className}
      >
        {text}
      </Link>
    );
  return (
    <Link
      to="/assignments/$assignmentId/grade"
      params={{ assignmentId }}
      search={{
        submission: entry.submission_id,
        question: entry.question_ids[0],
      }}
      className={className}
    >
      {text}
    </Link>
  );
}
