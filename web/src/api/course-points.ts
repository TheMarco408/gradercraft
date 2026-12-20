import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type CoursePoints = components['schemas']['CoursePoints'];
export type CoursePointsUpdate = components['schemas']['CoursePointsUpdate'];
export type BalanceQuestion = components['schemas']['BalanceQuestion'];
export type BalancePointsInput = components['schemas']['BalancePointsInput'];
export type BalancePointsResult = components['schemas']['BalancePointsResult'];

/** What new questions start with, and the course's usual total. */
export const coursePointsQuery = queryOptions({
  queryKey: ['course-points'],
  queryFn: async ({ signal }) =>
    readData(await client.GET('/api/course/points', { signal })),
});

/** Instructors only. `target_total: null` clears the usual total. */
export async function updateCoursePoints(patch: CoursePointsUpdate) {
  return readData(await client.PATCH('/api/course/points', { body: patch }));
}

/** New points that add up to `target`; nothing is saved. */
export async function balanceDraftPoints(
  body: BalancePointsInput,
  signal?: AbortSignal
) {
  return readData(
    await client.POST('/api/drafts/balance-points', { body, signal })
  );
}
