import { useQuery } from '@tanstack/react-query';
import { useSearch } from '@tanstack/react-router';
import { assignmentQAQuery, assignmentSourceQuery } from '@/api/queries';
import type { overviewRoute } from '@/router';
import { AssignmentEditor } from '@/components/assignment-editor';
import { AnswersRubricTable } from '@/components/answers-rubric-table';
import { KeySaveNotice } from '@/components/key-save-notice';
import { useKeySaves } from '@/stores/key-saves';
import { LAYOUT_LOCKED, LayoutLock } from '@/lib/layout-lock';
import { useCanChangeKey } from '@/hooks/use-can-change-key';

/**
 * Answers & rubric: a table of every question's points, correct
 * answers and rubric. `?view=editor` is the full question editor behind its
 * Edit questions & layout button; leaving it re-reads the key for the table.
 */
export default function AssignmentOverviewPage({
  data,
}: {
  data: typeof overviewRoute.types.loaderData;
}) {
  const { assignment, scans, submissions, outline } = data;
  // A page kept alive behind another route sees that route's search.
  const { view } = useSearch({ strict: false }) as { view?: 'editor' };
  // Read through the queries, not only the route's first load, so an answer
  // key that changes while this page is open — a rubric edited here — is shown without leaving the page.
  const { data: qa } = useQuery({
    ...assignmentQAQuery(assignment.id),
    initialData: data.qa,
  });
  const { data: source } = useQuery({
    ...assignmentSourceQuery(assignment.id),
    initialData: data.source,
  });
  const canChange = useCanChangeKey();
  const undone = useKeySaves((state) => state.undone);
  // Unlocked by default on purpose: a graded assignment's key
  // still takes any edit that keeps its questions, and the grades follow.
  // Only adding, removing or reordering questions waits, as with an outline.
  const graded = scans.batches.length > 0 || submissions.length > 0;
  const notice = <KeySaveNotice assignmentId={assignment.id} />;
  // The question editor changes the key, so a grader sees the read-only table instead.
  if (view !== 'editor' || !canChange)
    return (
      <>
        {notice}
        <AnswersRubricTable assignmentId={assignment.id} />
      </>
    );
  return (
    <LayoutLock.Provider value={graded ? LAYOUT_LOCKED : null}>
      {notice}
      <AssignmentEditor
        // Undo replaces the key underneath: open the restored one.
        key={`${assignment.id}-${undone}`}
        assignmentId={assignment.id}
        initialSource={source.qa_markdown}
        overview={{
          assignment,
          qa,
          styleId: outline.style_id,
          // Questions are added and removed here even with an outline: their
          // boxes move with them. Only grades lock them.
          structureLocked: graded,
          hasOutline: outline.versions_with_template.length > 0,
          graded,
        }}
      />
    </LayoutLock.Provider>
  );
}
