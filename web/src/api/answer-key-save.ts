/**
 * Changes to a saved answer key made from outside the editor's own fields,
 * through the same save the editor uses.
 */
import type { QueryClient } from '@tanstack/react-query';
import {
  assignmentQAQuery,
  assignmentSourceQuery,
  editAssignmentDraft,
  updateAssignment,
} from './queries';
import { findKeyItem } from '@/lib/answer-key-rows';
import { standardRubric } from '@/lib/standard-rubric';
import { questionDraft } from '@/lib/question-draft';
import { useKeySaves } from '@/stores/key-saves';

const fresh = { staleTime: 0 } as const;

/** Re-read the key and anything else built on it, such as the outline, the
 * pages per student of its scans, and its line in the assignments list. */
export async function refreshKey(client: QueryClient, assignmentId: string) {
  void client.invalidateQueries({ queryKey: ['assignment-summaries'] });
  await client
    .invalidateQueries({ queryKey: ['assignments', assignmentId] })
    .catch(() => undefined);
}

/**
 * Give every listed question or part that still has no rubric the standard
 * rubric, in one save of the whole key (so one Undo puts it all back).
 *
 * The key is read again first and only a question that is still without a
 * rubric is touched: one that got a rubric meanwhile keeps it. Returns how
 * many were filled.
 */
export async function addStandardRubrics(
  client: QueryClient,
  assignmentId: string,
  targets: { questionId: string; version: string | null }[],
  partialFraction: number
): Promise<number> {
  const [source, qa] = await Promise.all([
    client.fetchQuery({ ...assignmentSourceQuery(assignmentId), ...fresh }),
    client.fetchQuery({ ...assignmentQAQuery(assignmentId), ...fresh }),
  ]);
  const edits = targets.flatMap((target) => {
    const found = findKeyItem(qa, target.questionId, target.version);
    if (!found || found.hasParts || found.item.rubric?.length) return [];
    if (!(found.item.points > 0)) return [];
    return [
      {
        ...questionDraft(found.item, target.version ?? ''),
        rubric: standardRubric(found.item.points, partialFraction),
      },
    ];
  });
  if (!edits.length) return 0;
  const edited = await editAssignmentDraft(
    source.qa_markdown,
    edits,
    null,
    new AbortController().signal
  );
  if (edited.validation_error) throw new Error(edited.validation_error);
  const saved = await updateAssignment(
    assignmentId,
    edited.qa_markdown,
    source.qa_markdown,
    { remember: false }
  );
  useKeySaves.getState().record({
    assignmentId,
    regraded: saved.regraded,
    added: edits.length,
    before: source.qa_markdown,
    after: edited.qa_markdown,
  });
  await refreshKey(client, assignmentId);
  return edits.length;
}
