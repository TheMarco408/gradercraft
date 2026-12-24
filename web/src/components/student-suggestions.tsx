/**
 * The Submissions page's list of students graders suggested for papers that
 * already have one, for an instructor to approve or dismiss.
 */
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Link } from '@tanstack/react-router';
import {
  decideStudentSuggestion,
  studentSuggestionsQuery,
  suggestionInvalidations,
  type StudentSuggestion,
} from '@/api/student-suggestions';
import { when } from '@/lib/when';
import { ErrorAlert } from './error-alert';
import { Button } from './ui/button';

/** "Ann Li (7)", or the name alone when there is no ID. */
function person(name: string, id: string) {
  return [name || 'No name', id && `(${id})`].filter(Boolean).join(' ');
}

/** Shows nothing while no suggestion is waiting. Only for instructors: the
 * server refuses anyone else's decision. */
export function StudentSuggestions({ assignmentId }: { assignmentId: string }) {
  const { data, error } = useQuery(studentSuggestionsQuery(assignmentId));
  if (error)
    return (
      <ErrorAlert
        className="mb-4"
        title="The suggested students could not be loaded."
        error={error}
      />
    );
  if (!data?.length) return null;
  return (
    <section aria-label="Suggested students" className="mb-4 grid gap-2">
      <h2 className="text-sm font-medium">
        {data.length === 1
          ? '1 suggested student is waiting for you'
          : `${data.length} suggested students are waiting for you`}
      </h2>
      <ul className="divide-y border">
        {data.map((item) => (
          <Item key={item.id} assignmentId={assignmentId} item={item} />
        ))}
      </ul>
    </section>
  );
}

function Item({
  assignmentId,
  item,
}: {
  assignmentId: string;
  item: StudentSuggestion;
}) {
  const client = useQueryClient();
  const decide = useMutation({
    mutationFn: (decision: 'approve' | 'dismiss') =>
      decideStudentSuggestion(assignmentId, item.id, decision),
    // Also after a refusal, which means the list on the screen is out of date.
    onSettled: () =>
      Promise.all(
        suggestionInvalidations(assignmentId).map((queryKey) =>
          client.invalidateQueries({ queryKey })
        )
      ),
  });
  const suggested = person(item.student_name, item.student_id);
  return (
    <li className="flex flex-wrap items-center gap-3 px-3 py-2 text-sm">
      <div className="min-w-0 flex-1 basis-72">
        <p>
          <Link
            to="/assignments/$assignmentId/grade"
            params={{ assignmentId }}
            search={{ submission: item.submission_id }}
            className="underline-offset-4 hover:underline"
          >
            #{item.submission_id}
          </Link>{' '}
          · {person(item.current_name, item.current_id)} →{' '}
          <span className="font-medium">{suggested}</span>
        </p>
        <p className="whitespace-pre-wrap">{item.reason}</p>
        <p className="text-xs text-muted-foreground">
          Suggested by {item.suggested_by} on {when(item.created)}
        </p>
        {item.outdated && (
          <p className="text-xs text-amber-700 dark:text-amber-500">
            The paper's student changed after this was suggested, so it cannot
            be approved.
          </p>
        )}
        {decide.isError && <ErrorAlert error={decide.error} />}
      </div>
      <Button
        variant="outline"
        disabled={decide.isPending}
        aria-label={`Dismiss ${suggested} for submission ${item.submission_id}`}
        onClick={() => decide.mutate('dismiss')}
      >
        Dismiss
      </Button>
      <Button
        disabled={decide.isPending || item.outdated}
        aria-label={`Approve ${suggested} for submission ${item.submission_id}`}
        onClick={() => decide.mutate('approve')}
      >
        Approve
      </Button>
    </li>
  );
}
