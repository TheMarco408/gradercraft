import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type RemovalInfo = components['schemas']['RemovalInfo'];
export type RemovedSubmission = components['schemas']['RemovedInfo'];

/** What goes with a submission: for the confirm step (instructors only). */
export function removalInfoQuery(assignmentId: string, submissionId: number) {
  return queryOptions({
    queryKey: [
      'assignments',
      assignmentId,
      'submissions',
      submissionId,
      'removal',
    ],
    gcTime: 0,
    queryFn: async ({ signal }) =>
      readData(
        await client.GET(
          '/api/assignments/{assignment_id}/submissions/{submission_id}/removal',
          {
            params: {
              path: {
                assignment_id: assignmentId,
                submission_id: submissionId,
              },
            },
            signal,
          }
        )
      ),
  });
}

export function removedSubmissionsQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'removed-submissions'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET(
          '/api/assignments/{assignment_id}/removed-submissions',
          { params: { path: { assignment_id: assignmentId } }, signal }
        )
      ),
  });
}

export async function removeSubmission(
  assignmentId: string,
  submissionId: number
) {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/submissions/{submission_id}/remove',
      {
        params: {
          path: { assignment_id: assignmentId, submission_id: submissionId },
        },
      }
    )
  );
}

export async function restoreSubmission(
  assignmentId: string,
  submissionId: number
) {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/removed-submissions/{submission_id}/restore',
      {
        params: {
          path: { assignment_id: assignmentId, submission_id: submissionId },
        },
      }
    )
  );
}

/** Everything a removal or an Undo changes on screen. */
export const removalInvalidations = (assignmentId: string) => [
  ['assignments', assignmentId, 'submissions'],
  ['assignments', assignmentId, 'removed-submissions'],
  ['assignments', assignmentId, 'scans'],
  ['assignments', assignmentId, 'statistics'],
];
