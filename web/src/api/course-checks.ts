import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type CourseChecks = components['schemas']['CourseChecks'];
export type CourseChecksUpdate = components['schemas']['CourseChecksUpdate'];

export const courseChecksQuery = queryOptions({
  queryKey: ['course-checks'],
  queryFn: async ({ signal }) =>
    readData(await client.GET('/api/course/checks', { signal })),
});

/** Instructors only: change any of the course's remembered checks. */
export async function updateCourseChecks(patch: CourseChecksUpdate) {
  return readData(await client.PATCH('/api/course/checks', { body: patch }));
}
