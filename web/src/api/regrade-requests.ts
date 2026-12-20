import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type RegradeRequest = components['schemas']['RegradeRequest'];

export function regradeRequestsQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'regrade-requests'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/regrade-requests', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}

/** Staff record a student's request on one answer. */
export async function recordRegradeRequest(
  assignmentId: string,
  submissionId: number,
  questionId: string,
  reason: string
) {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}/regrade-requests',
      {
        params: {
          path: {
            assignment_id: assignmentId,
            submission_id: submissionId,
            question_id: questionId,
          },
        },
        body: { reason },
      }
    )
  );
}

/** Close an open request. Resolve after saving the new grade; Deny needs a reply. */
export async function closeRegradeRequest(
  assignmentId: string,
  requestId: number,
  decision: 'resolve' | 'deny',
  reply: string
) {
  return readData(
    await client.POST(
      decision === 'resolve'
        ? '/api/assignments/{assignment_id}/regrade-requests/{request_id}/resolve'
        : '/api/assignments/{assignment_id}/regrade-requests/{request_id}/deny',
      {
        params: {
          path: { assignment_id: assignmentId, request_id: requestId },
        },
        body: { reply },
      }
    )
  );
}

/** Refresh everything a request changes: its list and the scores' marks. */
export const regradeInvalidations = (assignmentId: string) => [
  ['assignments', assignmentId, 'regrade-requests'],
  ['assignments', assignmentId, 'submissions'],
];
