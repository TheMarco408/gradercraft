/**
 * The folders in which the teacher's own AI assistant copies a blank PDF into
 * a new assignment. Only the course's owner may use these.
 */
import { queryOptions } from '@tanstack/react-query';
import { client, readData, uploadPdf } from './client';
import type { components } from './schema';

export type NewAssignmentFolder = components['schemas']['NewAssignmentFolder'];
export type NewAssignmentFolders =
  components['schemas']['NewAssignmentFolders'];
export type NewAssignmentReview = components['schemas']['NewAssignmentReview'];

/** Every folder made for this course, newest first. */
export const newAssignmentFoldersQuery = queryOptions({
  queryKey: ['new-assignment-folders'],
  queryFn: async ({ signal }) =>
    readData(await client.GET('/api/assistant/new-assignments', { signal })),
  // The assistant writes in them at any time.
  staleTime: 0,
});

/** Make a folder with this PDF. `confirmUnfenced`: the teacher was told the
 * assistant is not fenced on this system and goes on anyway. */
export function makeNewAssignmentFolder(
  file: File,
  confirmUnfenced: boolean,
  progress?: (percent: number) => void
) {
  const query = new URLSearchParams({
    filename: file.name,
    confirm_unfenced: String(confirmUnfenced),
  });
  return uploadPdf<NewAssignmentFolder>(
    'POST',
    `/api/assistant/new-assignments?${query}`,
    file,
    progress
  );
}

/** What the assistant wrote, ready for the editor, or what is wrong with it. */
export async function reviewNewAssignment(name: string) {
  return readData(
    await client.POST('/api/assistant/new-assignments/{name}/review', {
      params: { path: { name } },
    })
  );
}

export async function deleteNewAssignmentFolder(name: string) {
  await client.DELETE('/api/assistant/new-assignments/{name}', {
    params: { path: { name } },
  });
}
