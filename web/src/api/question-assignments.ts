import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type QuestionAssignments = components['schemas']['QuestionAssignments'];

export function questionAssignmentsQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'question-assignments'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET(
          '/api/assignments/{assignment_id}/question-assignments',
          { params: { path: { assignment_id: assignmentId } }, signal }
        )
      ),
  });
}

/** Instructors only: replace the assignment's question assignments. */
export async function saveQuestionAssignments(
  assignmentId: string,
  assignments: Record<string, string>
) {
  return readData(
    await client.PUT('/api/assignments/{assignment_id}/question-assignments', {
      params: { path: { assignment_id: assignmentId } },
      body: { assignments },
    })
  );
}
