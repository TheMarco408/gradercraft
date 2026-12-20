import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type ScanSetup = components['schemas']['ScanSetup'];
export type ScanSetupUpdate = components['schemas']['ScanSetupUpdate'];
export type CheckSplitsChoice = ScanSetup['course_check_splits'];

/** How an assignment's scans split: pages per student and checks. */
export function scanSetupQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'scan-setup'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/scan-setup', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}

/** Instructors only. Fields left out stay as they are. */
export async function updateScanSetup(
  assignmentId: string,
  patch: ScanSetupUpdate
) {
  return readData(
    await client.PATCH('/api/assignments/{assignment_id}/scan-setup', {
      params: { path: { assignment_id: assignmentId } },
      body: patch,
    })
  );
}
