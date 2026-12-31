/**
 * Boxes drawn on one paper alone: for a student who answered on their own
 * paper, or outside the printed box. The server cuts the pictures; the web app
 * draws and sends the boxes.
 */
import { queryOptions } from '@tanstack/react-query';
import { client, readData, workspaceUrl } from './client';
import type { RegionBox } from './outline';

export type QuestionBoxes = { question_id: string; boxes: RegionBox[] };

export type PaperBoxesUpdate = {
  /** Of the boxes these were drawn on. */
  revision: string;
  own_paper: boolean;
  no_name: boolean;
  name_box: RegionBox | null;
  id_box: RegionBox | null;
  questions: QuestionBoxes[];
};

/** A paper's boxes as they are stored. */
export type PaperBoxes = PaperBoxesUpdate & { unchecked: boolean };

/** One paper's boxes. The key starts with the assignment's, so any change to
 * the assignment loads them again. */
export function paperBoxesQuery(assignmentId: string, submissionId: number) {
  return queryOptions({
    queryKey: [
      'assignments',
      assignmentId,
      'submissions',
      submissionId,
      'boxes',
    ],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET(
          '/api/assignments/{assignment_id}/submissions/{submission_id}/boxes',
          {
            params: {
              path: {
                assignment_id: assignmentId,
                submission_id: submissionId,
              },
            },
            signal,
          }
        )
      ),
  });
}

/** Where things are on one paper's own pages. `identity_known` is false when
 * the name's place is not known, even if some `identity` boxes are given. */
export type PaperPlaces = {
  questions: QuestionBoxes[];
  identity: RegionBox[];
  identity_known: boolean;
};

/** Where one paper's answers, name and ID are, on the pages of its own PDF.
 * The key starts with the assignment's, so any change to the assignment, such
 * as boxes drawn on the paper, makes the places out of date.
 *
 * The full paper covers names by these places, so they are never assumed to
 * be right: they are read again each time the full paper opens. After that
 * only a change makes them old (`isStale`), not time passing. */
export function paperPlacesQuery(assignmentId: string, submissionId: number) {
  return queryOptions({
    queryKey: [
      'assignments',
      assignmentId,
      'submissions',
      submissionId,
      'places',
    ],
    staleTime: Infinity,
    refetchOnMount: 'always',
    queryFn: async ({ signal }) =>
      readData(
        await client.GET(
          '/api/assignments/{assignment_id}/submissions/{submission_id}/places',
          {
            params: {
              path: {
                assignment_id: assignmentId,
                submission_id: submissionId,
              },
            },
            signal,
          }
        )
      ),
  });
}

/** Save a paper's boxes. The answers whose picture changes are cut again
 * before this returns. */
export async function savePaperBoxes(
  assignmentId: string,
  submissionId: number,
  update: PaperBoxesUpdate
) {
  return readData(
    await client.PUT(
      '/api/assignments/{assignment_id}/submissions/{submission_id}/boxes',
      {
        params: {
          path: { assignment_id: assignmentId, submission_id: submissionId },
        },
        body: update,
      }
    )
  );
}

/** The paper's own PDF, every page the student handed in. */
export function paperPdfUrl(assignmentId: string, submissionId: number) {
  return workspaceUrl(
    `/api/assignments/${encodeURIComponent(assignmentId)}/submissions/${submissionId}/pdf`
  );
}
