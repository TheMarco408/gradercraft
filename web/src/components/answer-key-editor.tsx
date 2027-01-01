/**
 * The answer-key editor of a saved assignment with the data its pages load:
 * Questions and Answers & rubric are this, showing different halves.
 */
import { useQuery } from '@tanstack/react-query';
import { answerFieldsQuery, keyCheckQuery } from '@/api/queries';
import { AssignmentEditor } from '@/components/assignment-editor';
import type { EditorView } from '@/components/visual-question-editor';
import { useAnswerKey, type AnswerKeyData } from '@/hooks/use-answer-key';
import { useKeySaves } from '@/stores/key-saves';
import { LAYOUT_LOCKED, LayoutLock } from '@/lib/layout-lock';

export function AnswerKeyEditor({
  data,
  view,
}: {
  data: AnswerKeyData;
  view: EditorView;
}) {
  const { assignment, scans, submissions, outline } = data;
  const key = useAnswerKey(data);
  const fields = useQuery(answerFieldsQuery(assignment.id));
  const check = useQuery(keyCheckQuery(assignment.id));
  const undone = useKeySaves((state) => state.undone);
  // Unlocked by default on purpose: a graded assignment's key
  // still takes any edit that keeps its questions, and the grades follow.
  // Only adding, removing or reordering questions waits.
  const graded = scans.batches.length > 0 || submissions.length > 0;
  return (
    <LayoutLock.Provider value={graded ? LAYOUT_LOCKED : null}>
      <AssignmentEditor
        // Undo replaces the key underneath: open the restored one.
        key={`${assignment.id}-${undone}`}
        view={view}
        assignmentId={assignment.id}
        initialSource={key.source.qa_markdown}
        overview={{
          assignment,
          qa: key.qa,
          fields: fields.data,
          check: check.data,
          styleId: outline.style_id,
          // Questions are added and removed here even with an outline, which
          // follows them. Only grades lock them.
          structureLocked: graded,
          versionsWithOwnPdf: outline.versions_with_own_pdf,
          graded,
        }}
      />
    </LayoutLock.Provider>
  );
}
