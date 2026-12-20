/**
 * What a person should look at before an assignment is handed back. The server
 * works the list out; the web app only shows it.
 */
import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type NeedsLook = components['schemas']['NeedsLook'];

/** An assignment's list. Any change to the assignment loads it again, because
 * its key starts with the assignment's. */
export function needsLookQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'needs-look'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/needs-look', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}
