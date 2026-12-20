import { queryOptions } from '@tanstack/react-query';
import { readData, serverClient } from './client';
import type { components } from './schema';
import { currentTerm, type Course, type Term } from './workspace';

export type NextTermCourse = components['schemas']['NextTermCourse'];

/** The term after this one: fall → spring next year; spring and summer → fall. */
export function nextTerm(course: Pick<Course, 'term' | 'year'>): {
  term: Term;
  year: number;
} {
  const { term, year } = course;
  if (!term || !year) return currentTerm();
  if (term === 'fall') return { term: 'spring', year: year + 1 };
  if (term === 'winter') return { term: 'spring', year };
  return { term: 'fall', year };
}

/** Make a new course from this one's setup; the answer is the new course. */
export async function startNextTerm(workspaceId: string, body: NextTermCourse) {
  return readData(
    await serverClient.POST('/api/workspaces/{workspace_id}/next-term', {
      params: { path: { workspace_id: workspaceId } },
      body,
    })
  );
}

/** The bytes Delete course would free for this course. */
export function freedSpaceQuery(workspaceId: string) {
  return queryOptions({
    queryKey: ['freed-space', workspaceId],
    queryFn: async ({ signal }) =>
      readData(
        await serverClient.GET('/api/workspaces/{workspace_id}/freed-space', {
          params: { path: { workspace_id: workspaceId } },
          signal,
        })
      ),
    staleTime: 0,
  });
}
