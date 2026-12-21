/**
 * Whether an assignment can be handed back. The server does the checking; the
 * web app only shows what it found.
 */
import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type HandBackCheck = components['schemas']['HandBackCheck'];
export type HandBackProblem = components['schemas']['HandBackProblem'];

/** An assignment's check. Any change to the assignment loads it again, because
 * its key starts with the assignment's. */
export function handBackCheckQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'hand-back-check'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/hand-back-check', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}
