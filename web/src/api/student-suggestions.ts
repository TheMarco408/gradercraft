/**
 * Another student suggested for a paper that already has one. A grader
 * suggests, the paper stays as it is, and an instructor approves or dismisses.
 */
import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type StudentSuggestion = components['schemas']['StudentSuggestion'];
export type StudentSuggestionCreate =
  components['schemas']['StudentSuggestionCreate'];

/** The suggestions still waiting: all for an instructor, a grader's own. */
export function studentSuggestionsQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'student-suggestions'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET(
          '/api/assignments/{assignment_id}/student-suggestions',
          { params: { path: { assignment_id: assignmentId } }, signal }
        )
      ),
  });
}

/** Suggest another student; the paper keeps the one it has meanwhile. */
export async function suggestStudent(
  assignmentId: string,
  submissionId: number,
  suggestion: StudentSuggestionCreate
) {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/submissions/{submission_id}/student-suggestions',
      {
        params: {
          path: { assignment_id: assignmentId, submission_id: submissionId },
        },
        body: suggestion,
      }
    )
  );
}

/** Instructors only. Approving fails when the paper's student changed since. */
export async function decideStudentSuggestion(
  assignmentId: string,
  suggestionId: number,
  decision: 'approve' | 'dismiss'
) {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/student-suggestions/{suggestion_id}/{decision}',
      {
        params: {
          path: {
            assignment_id: assignmentId,
            suggestion_id: suggestionId,
            decision,
          },
        },
      }
    )
  );
}

/** What to load again after a decision: a paper's student may be another. */
export const suggestionInvalidations = (assignmentId: string) => [
  ['assignments', assignmentId, 'student-suggestions'],
  ['assignments', assignmentId, 'submissions'],
  ['assignments', assignmentId, 'canvas', 'grades'],
];
