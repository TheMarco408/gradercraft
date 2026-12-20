import { queryOptions } from '@tanstack/react-query';
import { readData, serverClient, uploadFile } from './client';
import type { components } from './schema';
import type { CourseSummary } from './workspace';

export type CopyJob = components['schemas']['CopyJob'];
export type UploadedCopy = components['schemas']['UploadedCopy'];

export const courseCopySuffix = '.gradercraft-copy';

export async function saveCourseCopy(
  workspaceId: string,
  passphrase: string | null,
  remember: boolean
) {
  return readData(
    await serverClient.POST('/api/workspaces/{workspace_id}/copies', {
      params: { path: { workspace_id: workspaceId } },
      body: { passphrase, remember },
    })
  );
}

/** A saving copy, asked again every half second until it is ready or failed. */
export function copyJobQuery(jobId: string) {
  return queryOptions({
    queryKey: ['course-copies', jobId],
    queryFn: async ({ signal }) =>
      readData(
        await serverClient.GET('/api/course-copies/{job_id}', {
          params: { path: { job_id: jobId } },
          signal,
        })
      ),
    refetchInterval: (query) =>
      query.state.data?.status === 'saving' || !query.state.data ? 500 : false,
  });
}

export function copyFileUrl(jobId: string) {
  return `/api/course-copies/${encodeURIComponent(jobId)}/file`;
}

export function uploadCourseCopy(
  file: File,
  progress?: (percent: number) => void
): Promise<UploadedCopy> {
  const query = new URLSearchParams({ filename: file.name });
  return uploadFile(
    'POST',
    `/api/course-copies/uploads?${query}`,
    file,
    'application/octet-stream',
    progress
  );
}

export async function openCourseCopy(
  uploadId: string,
  passphrase: string | null
): Promise<CourseSummary> {
  return readData(
    await serverClient.POST('/api/course-copies/uploads/{upload_id}/open', {
      params: { path: { upload_id: uploadId } },
      body: { passphrase },
    })
  );
}
