import { queryOptions } from '@tanstack/react-query';
import { readData, serverClient } from './client';
import type { components } from './schema';

export type ComputerDetails = components['schemas']['ComputerDetails'];
export type CoursesFolder = components['schemas']['CoursesFolder'];
export type CourseStorageDetails =
  components['schemas']['CourseStorageDetails'];

export const computerQuery = queryOptions({
  queryKey: ['help', 'computer'],
  queryFn: async ({ signal }) =>
    readData(await serverClient.GET('/api/help/computer', { signal })),
  staleTime: 60_000,
});

/** What is in the folder new courses go in; for the person at this computer. */
export const coursesFolderQuery = queryOptions({
  queryKey: ['help', 'courses-folder'],
  queryFn: async ({ signal }) =>
    readData(await serverClient.GET('/api/help/courses-folder', { signal })),
});

/** Open that folder in Finder, Explorer or the file manager. */
export async function showCoursesFolder() {
  // A failed request throws in the client's error middleware.
  await serverClient.POST('/api/help/courses-folder/show');
}

export function courseStorageQuery(workspaceId: string) {
  return queryOptions({
    queryKey: ['help', 'storage', workspaceId],
    queryFn: async ({ signal }) =>
      readData(
        await serverClient.GET('/api/help/courses/{workspace_id}/storage', {
          params: { path: { workspace_id: workspaceId } },
          signal,
        })
      ),
    staleTime: 30_000,
  });
}

export async function showCourseFolder(workspaceId: string) {
  await serverClient.POST('/api/help/courses/{workspace_id}/show-folder', {
    params: { path: { workspace_id: workspaceId } },
  });
}
