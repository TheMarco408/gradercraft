import type { QueryClient } from '@tanstack/react-query';
import {
  answerFieldsQuery,
  assignmentQAQuery,
  assignmentSourceQuery,
  editAssignmentDraft,
  keyCheckQuery,
  updateAssignment,
} from './queries';
import {
  answersEdit,
  findKeyItem,
  pointsEdits,
  sameList,
} from '@/lib/answer-key-rows';
import { standardRubric } from '@/lib/standard-rubric';
import { questionDraft } from '@/lib/question-draft';
import { useKeySaves } from '@/stores/key-saves';

/** The key is not what the person saw when they began: someone else changed it. */
export class KeyChanged extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'KeyChanged';
  }
}

/** What one cell changes; `was` is what the person saw, to detect a newer key. */
export type KeyChange =
  | { kind: 'points'; was: number; now: number }
  | { kind: 'answers'; was: string[]; now: string[] };

const fresh = { staleTime: 0 } as const;

/** Re-read everything the table shows, and anything else built on the key. */
export async function refreshKey(client: QueryClient, assignmentId: string) {
  await client
    .invalidateQueries({ queryKey: ['assignments', assignmentId] })
    .catch(() => undefined);
}

/**
 * Save one question's points or answers through the answer key's own save
 * (the route the question editor uses), against the key as it is now.
 *
 * It reads the key again first, so the edit is made on the current text. When
 * the cell is no longer what the person saw, or the save is refused because
 * the file moved on, nothing is written and the newer key is shown instead.
 */
export async function saveKeyChange(
  client: QueryClient,
  assignmentId: string,
  target: { questionId: string; version: string | null },
  change: KeyChange
) {
  const [source, qa, fields] = await Promise.all([
    client.fetchQuery({ ...assignmentSourceQuery(assignmentId), ...fresh }),
    client.fetchQuery({ ...assignmentQAQuery(assignmentId), ...fresh }),
    client.fetchQuery({ ...answerFieldsQuery(assignmentId), ...fresh }),
  ]);
  const found = findKeyItem(qa, target.questionId, target.version);
  const field = fields.find(
    (item) =>
      item.question_id === target.questionId &&
      (item.version ?? null) === target.version
  );
  if (!found || !field)
    throw new KeyChanged(
      `Question ${target.questionId} is not in the answer key any more.`
    );
  const unchanged =
    change.kind === 'points'
      ? field.points === change.was
      : sameList(field.answers, change.was);
  if (!unchanged) {
    await refreshKey(client, assignmentId);
    throw new KeyChanged(
      `This ${change.kind === 'points' ? 'value' : 'answer'} was changed somewhere else since you opened it. The newer answer key is shown; nothing was overwritten.`
    );
  }
  const edits =
    change.kind === 'points'
      ? pointsEdits(found, target.version, change.now)
      : [answersEdit(found, field, target.version, change.now)].filter(
          (edit) => edit !== null
        );
  if (!edits.length) return;
  const edited = await editAssignmentDraft(
    source.qa_markdown,
    edits,
    null,
    new AbortController().signal
  );
  if (edited.validation_error) throw new Error(edited.validation_error);
  await updateAssignment(assignmentId, edited.qa_markdown, source.qa_markdown);
  await refreshKey(client, assignmentId);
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

/** The key check, read again whenever the key is. */
export const keyCheckFresh = (assignmentId: string) => ({
  ...keyCheckQuery(assignmentId),
  ...fresh,
});
