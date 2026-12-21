import type { QueryClient } from '@tanstack/react-query';
import { useKeySaves } from '@/stores/key-saves';
import {
  changeCount,
  ImportOutOfDate,
  importEdits,
  type AnswerImportReview,
  type ReviewRow,
  type RowChoice,
} from '@/lib/answer-import';
import { client, readData } from './client';
import {
  answerFieldsQuery,
  assignmentQAQuery,
  assignmentSourceQuery,
  editAssignmentDraft,
  updateAssignment,
} from './queries';
import { refreshKey } from './answer-key-save';

const fresh = { staleTime: 0 } as const;

const body = {
  bodySerializer: (content: Blob | string) => content,
  headers: { 'Content-Type': 'application/octet-stream' },
};

/** The server's reading of a key file (or rows pasted from a spreadsheet,
 * sent as `pasted.tsv`): what it would change. Nothing is saved. */
export async function previewAnswerImport(
  assignmentId: string,
  filename: string,
  content: Blob | string
): Promise<AnswerImportReview> {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/answer-import/preview',
      {
        ...body,
        body: content as never,
        params: {
          path: { assignment_id: assignmentId },
          query: { filename },
        },
      }
    )
  );
}

const paths = {
  folder:
    '/api/assignments/{assignment_id}/answer-import/handwritten/key-folder',
  fromFolder:
    '/api/assignments/{assignment_id}/answer-import/key-folders/{name}/preview',
} as const;

/** A folder for the AI assistant with the blank assignment and the teacher's
 * filled-in copy (never student work). */
export async function makeHandwrittenKeyFolder(
  assignmentId: string,
  file: File,
  confirmUnfenced = false
) {
  return readData(
    await client.POST(paths.folder, {
      ...body,
      body: file as never,
      params: {
        path: { assignment_id: assignmentId },
        query: { filename: file.name, confirm_unfenced: confirmUnfenced },
      },
    })
  );
}

/** The review of the key the assistant wrote in that folder. Nothing is saved. */
export async function previewKeyFolder(
  assignmentId: string,
  name: string
): Promise<AnswerImportReview> {
  return readData(
    await client.POST(paths.fromFolder, {
      params: { path: { assignment_id: assignmentId, name } },
    })
  );
}

/**
 * Save what the teacher kept, as one save of the whole key through the
 * ordinary answer-key save (revision check and re-scoring included), so one
 * Undo puts it all back. Returns how many questions changed.
 */
export async function applyAnswerImport(
  queryClient: QueryClient,
  assignmentId: string,
  review: AnswerImportReview,
  choices: Record<string, RowChoice>
): Promise<number> {
  const [source, qa, fields] = await Promise.all([
    queryClient.fetchQuery({
      ...assignmentSourceQuery(assignmentId),
      ...fresh,
    }),
    queryClient.fetchQuery({ ...assignmentQAQuery(assignmentId), ...fresh }),
    queryClient.fetchQuery({ ...answerFieldsQuery(assignmentId), ...fresh }),
  ]);
  let markdown: string;
  let changed: number;
  if (review.create) {
    if (fields.length)
      throw new ImportOutOfDate(
        'This assignment has questions now. Read the file again.'
      );
    markdown = review.create.markdown;
    changed = review.create.rows.length;
  } else {
    const edits = importEdits(
      qa,
      fields,
      (review.rows ?? []) as ReviewRow[],
      choices
    );
    if (!edits.length) return 0;
    const edited = await editAssignmentDraft(
      source.qa_markdown,
      edits,
      null,
      new AbortController().signal
    );
    if (edited.validation_error) throw new Error(edited.validation_error);
    markdown = edited.qa_markdown;
    changed = changeCount(review.rows ?? [], choices);
  }
  const saved = await updateAssignment(
    assignmentId,
    markdown,
    source.qa_markdown,
    {
      remember: false,
    }
  );
  useKeySaves.getState().record({
    assignmentId,
    regraded: saved.regraded,
    imported: changed,
    before: source.qa_markdown,
    after: markdown,
  });
  await refreshKey(queryClient, assignmentId);
  return changed;
}
