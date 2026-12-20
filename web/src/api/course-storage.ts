import { queryOptions } from '@tanstack/react-query';
import { readData, serverClient } from './client';
import type { components } from './schema';

export type CourseStorage = components['schemas']['CourseStorage'];
export type FolderCheckResult = components['schemas']['FolderCheckResult'];
export type FolderPurpose =
  components['schemas']['FolderCheckRequest']['purpose'];

export const courseStorageSettingQuery = queryOptions({
  queryKey: ['course-storage'],
  queryFn: async ({ signal }) =>
    readData(await serverClient.GET('/api/course-storage', { signal })),
});

/** Where the course's folder goes by default, for the name typed so far. */
export function suggestedFolderQuery(course: {
  number: string;
  name: string;
  term: components['schemas']['SuggestRequest']['term'];
  year: number | null;
}) {
  return queryOptions({
    queryKey: ['course-storage', 'suggest', course],
    queryFn: async () =>
      readData(
        await serverClient.POST('/api/course-storage/suggest', {
          body: course,
        })
      ),
    staleTime: 10_000,
  });
}

export function folderCheckQuery(
  path: string,
  purpose: FolderPurpose,
  workspaceId?: string
) {
  return queryOptions({
    queryKey: ['course-storage', 'check', path, purpose, workspaceId],
    queryFn: async () =>
      readData(
        await serverClient.POST('/api/course-storage/check', {
          body: { path, purpose, workspace_id: workspaceId ?? null },
        })
      ),
    staleTime: 0,
  });
}

export async function setDefaultCourseFolder(path: string | null) {
  return readData(
    await serverClient.PUT('/api/course-storage', { body: { path } })
  );
}

export async function moveCourse(workspaceId: string, folder: string) {
  return readData(
    await serverClient.POST('/api/workspaces/{workspace_id}/move', {
      params: { path: { workspace_id: workspaceId } },
      body: { folder },
    })
  );
}
