/**
 * Keeping an assignment as a folder: saving one on the server's computer,
 * downloading it as a .zip in a browser elsewhere, and reading the answer key
 * of one back for Import answers.
 */
import type { AnswerImportReview } from '@/lib/answer-import';
import { client, readData, workspaceUrl } from './client';

/**
 * Write the assignment as a new folder. Without `path` the server shows its
 * folder window; `path` of the result is null when that window was closed.
 * `includePdf` puts the blank assignment PDF in.
 */
export async function saveAssignmentFolder(
  assignmentId: string,
  includePdf: boolean,
  path?: string
) {
  return readData(
    await client.POST('/api/assignments/{assignment_id}/folder', {
      params: { path: { assignment_id: assignmentId } },
      body: {
        include_pdf: includePdf,
        ...(path === undefined ? {} : { path }),
      },
    })
  );
}

/** The same folder as a .zip file, with what could not be put in it. */
export async function downloadAssignmentZip(
  assignmentId: string,
  includePdf: boolean
) {
  const result = await client.GET(
    '/api/assignments/{assignment_id}/folder.zip',
    {
      params: {
        path: { assignment_id: assignmentId },
        query: { include_pdf: includePdf },
      },
      parseAs: 'blob',
    }
  );
  const blob = readData(result) as Blob;
  // A header holds only plain characters, so the list is percent-encoded.
  const listed = result.response.headers.get('x-download-problems');
  const problems = listed
    ? (JSON.parse(decodeURIComponent(listed)) as string[])
    : [];
  return { blob, problems };
}

/** Where the blank assignment PDF of a version is, the same file the folder
 * gets. */
export function blankPdfUrl(assignmentId: string, version: string) {
  const query = new URLSearchParams({ version });
  return workspaceUrl(
    `/api/assignments/${encodeURIComponent(assignmentId)}/blank-pdf?${query}`
  );
}

/** What importing the answer key of a folder would change. Nothing in the
 * assignment is saved. */
export async function previewFolderImport(
  assignmentId: string,
  path: string
): Promise<AnswerImportReview> {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/answer-import/folder/preview',
      {
        params: { path: { assignment_id: assignmentId } },
        body: { path },
      }
    )
  );
}
