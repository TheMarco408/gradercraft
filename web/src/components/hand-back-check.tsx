/**
 * The "Ready to hand back?" panel, shown where a teacher makes feedback PDFs or
 * sends grades to Canvas. It lists what is missing and where to fix it, but it
 * only warns: the buttons around it stay enabled.
 */
import type { ReactNode } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Link } from '@tanstack/react-router';
import { CircleAlert, CircleCheck, TriangleAlert } from 'lucide-react';
import {
  handBackCheckQuery,
  type HandBackCheck as Check,
  type HandBackProblem,
} from '@/api/hand-back';
import type { Column } from '@/lib/grade-columns';
import { usePreferences } from '@/stores/preferences';

/** Problems about whose paper it is, which are fixed on the Submissions page. */
const aboutStudent = new Set<HandBackProblem['reason']>([
  'no-student-id',
  'odd-student-id',
  'off-roster',
  'duplicate-student-id',
  'identity-unsure',
  'no-paper',
]);

type Example = HandBackProblem['examples'][number];

/** Who an example is about. While grading is anonymous, only the paper number. */
function who(example: Example, anonymous: boolean) {
  if (!anonymous && example.student_name) return example.student_name;
  return example.submission_id === null
    ? 'Student without a submission'
    : `Submission ${example.submission_id}`;
}

/**
 * What to show of a check. While grading is anonymous, a student without a
 * paper is only a name, so that problem is left out.
 */
function shownProblems(check: Check, anonymous: boolean) {
  return check.problems.filter(
    (problem) => !(anonymous && problem.reason === 'no-paper')
  );
}

export function HandBackCheck({
  assignmentId,
  columnsOf,
}: {
  assignmentId: string;
  /** The questions of a paper, for the numbers printed on it. */
  columnsOf?: (submissionId: number | null) => Column[];
}) {
  const anonymous = usePreferences((state) => state.anonymousGrading);
  const { data, error } = useQuery(handBackCheckQuery(assignmentId));
  if (error)
    return (
      <p className="text-sm text-muted-foreground">
        Could not check whether this is ready to hand back.
      </p>
    );
  if (!data)
    return (
      <p className="text-sm text-muted-foreground">
        Checking whether this is ready to hand back…
      </p>
    );
  const problems = shownProblems(data, anonymous);
  const blocking = problems.filter((problem) => problem.kind === 'blocking');
  const warnings = problems.filter((problem) => problem.kind === 'warning');
  return (
    <section
      aria-label="Ready to hand back?"
      className="grid gap-2 rounded-md border p-3 text-sm"
    >
      <h3 className="flex items-center gap-2 font-medium">
        Ready to hand back?
        <span
          className={data.ready ? 'text-chart-2' : 'font-medium text-chart-4'}
        >
          {data.ready ? 'Ready' : 'Not ready yet'}
        </span>
      </h3>
      <p className="text-muted-foreground">
        {data.graded_answers} of {data.total_answers} answers graded
        {data.papers > 0 &&
          ` on ${data.papers} ${data.papers === 1 ? 'paper' : 'papers'}`}
        .
      </p>
      {data.ready && problems.length === 0 && (
        <p className="flex items-center gap-1.5">
          <CircleCheck aria-hidden="true" className="size-4" />
          Nothing is missing.
        </p>
      )}
      <ProblemList
        title="Fix before handing back"
        icon={<CircleAlert aria-hidden="true" className="size-4" />}
        problems={blocking}
        assignmentId={assignmentId}
        anonymous={anonymous}
        columnsOf={columnsOf}
      />
      <ProblemList
        title="Worth a look"
        icon={<TriangleAlert aria-hidden="true" className="size-4" />}
        problems={warnings}
        assignmentId={assignmentId}
        anonymous={anonymous}
        columnsOf={columnsOf}
      />
    </section>
  );
}

function ProblemList({
  title,
  icon,
  problems,
  assignmentId,
  anonymous,
  columnsOf,
}: {
  title: string;
  icon: ReactNode;
  problems: HandBackProblem[];
  assignmentId: string;
  anonymous: boolean;
  columnsOf?: (submissionId: number | null) => Column[];
}) {
  if (problems.length === 0) return null;
  return (
    <div className="grid gap-1.5">
      <p className="flex items-center gap-1.5 font-medium">
        {icon}
        {title}
      </p>
      <ul className="grid gap-1.5 pl-5">
        {problems.map((problem) => (
          <li key={problem.reason} className="list-disc">
            <p>{problem.detail}</p>
            {problem.question_ids.length > 0 && (
              <p className="text-muted-foreground">
                Questions: {questionLabels(problem, columnsOf)}
              </p>
            )}
            <p className="text-muted-foreground">
              {problem.examples.map((example, index) => (
                <span key={`${example.submission_id}-${index}`}>
                  {index > 0 && ', '}
                  <ExampleLink
                    assignmentId={assignmentId}
                    reason={problem.reason}
                    example={example}
                    anonymous={anonymous}
                  />
                </span>
              ))}
              {problem.more > 0 && ` and ${problem.more} more`}
            </p>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** The questions of a problem as the paper prints them ("1.1, 2"). */
function questionLabels(
  problem: HandBackProblem,
  columnsOf: ((submissionId: number | null) => Column[]) | undefined
) {
  const columns = problem.examples.flatMap((example) =>
    columnsOf ? columnsOf(example.submission_id) : []
  );
  return problem.question_ids
    .map((id) => columns.find((column) => column.id === id)?.label ?? id)
    .join(', ');
}

/** Opens the answer on the Grade page, or the Submissions page when the
 * problem is about the student. */
function ExampleLink({
  assignmentId,
  reason,
  example,
  anonymous,
}: {
  assignmentId: string;
  reason: HandBackProblem['reason'];
  example: Example;
  anonymous: boolean;
}) {
  const className = 'underline underline-offset-4';
  const label = who(example, anonymous);
  if (example.submission_id === null || aboutStudent.has(reason))
    return (
      <Link
        to="/assignments/$assignmentId/submissions"
        params={{ assignmentId }}
        className={className}
      >
        {label}
      </Link>
    );
  return (
    <Link
      to="/assignments/$assignmentId/grade"
      params={{ assignmentId }}
      search={{
        submission: example.submission_id,
        question: example.question_ids[0],
      }}
      className={className}
    >
      {label}
    </Link>
  );
}
