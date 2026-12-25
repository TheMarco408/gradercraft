/**
 * Answers & rubric: the question editor of an assignment, where its key is
 * written. A person who may not change the key (a grader) reads the same key
 * as a clean, printable page instead.
 */
import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Printer } from 'lucide-react';
import {
  answerFieldsQuery,
  assignmentQAQuery,
  assignmentSourceQuery,
  keyCheckQuery,
} from '@/api/queries';
import type { overviewRoute } from '@/router';
import { AnswerKeySheet } from '@/components/answer-key-sheet';
import { AssignmentEditor } from '@/components/assignment-editor';
import { PageHeading } from '@/components/page-heading';
import { Button } from '@/components/ui/button';
import { VersionChoice } from '@/components/version-choice';
import { useKeySaves } from '@/stores/key-saves';
import { LAYOUT_LOCKED, LayoutLock } from '@/lib/layout-lock';
import {
  KEY_INSTRUCTORS_ONLY,
  useCanChangeKey,
} from '@/hooks/use-can-change-key';

type Data = typeof overviewRoute.types.loaderData;

export default function AssignmentOverviewPage({ data }: { data: Data }) {
  const { assignment, scans, submissions, outline } = data;
  // Read through the queries, not only the route's first load, so a key that
  // changes while this page is open (imported answers, say) is shown.
  const qa = useQuery({
    ...assignmentQAQuery(assignment.id),
    initialData: data.qa,
  });
  const source = useQuery({
    ...assignmentSourceQuery(assignment.id),
    initialData: data.source,
  });
  const fields = useQuery(answerFieldsQuery(assignment.id));
  const check = useQuery(keyCheckQuery(assignment.id));
  // The text and its parsed form arrive separately. The editor must get the
  // two of the same save, so a new pair is taken only once both are read.
  const [key, setKey] = useState({ qa: data.qa, source: data.source });
  if (
    !qa.isFetching &&
    !source.isFetching &&
    !qa.isError &&
    !source.isError &&
    (key.qa !== qa.data || key.source !== source.data)
  )
    setKey({ qa: qa.data, source: source.data });
  const canChange = useCanChangeKey();
  const undone = useKeySaves((state) => state.undone);
  // Unlocked by default on purpose: a graded assignment's key
  // still takes any edit that keeps its questions, and the grades follow.
  // Only adding, removing or reordering questions waits, as with an outline.
  const graded = scans.batches.length > 0 || submissions.length > 0;
  if (!canChange) return <ReadOnlyKey preview={key.qa} />;
  return (
    <LayoutLock.Provider value={graded ? LAYOUT_LOCKED : null}>
      <AssignmentEditor
        // Undo replaces the key underneath: open the restored one.
        key={`${assignment.id}-${undone}`}
        assignmentId={assignment.id}
        initialSource={key.source.qa_markdown}
        overview={{
          assignment,
          qa: key.qa,
          fields: fields.data,
          check: check.data,
          styleId: outline.style_id,
          // Questions are added and removed here even with an outline: their
          // boxes move with them. Only grades lock them.
          structureLocked: graded,
          hasOutline: outline.versions_with_template.length > 0,
          versionsWithOwnPdf: outline.versions_with_own_pdf,
          graded,
        }}
      />
    </LayoutLock.Provider>
  );
}

/** The key as a grader sees it: to read and print, with nothing to change. */
function ReadOnlyKey({ preview }: { preview: Data['qa'] }) {
  const [chosen, setChosen] = useState('');
  const versions = preview.document.versions ?? [];
  const version = versions.includes(chosen) ? chosen : (versions[0] ?? '');
  return (
    // As narrow as the key below, so the heading's buttons line up with it.
    <div className="flex min-h-0 w-full max-w-3xl flex-1 flex-col">
      <PageHeading
        title="Answers & rubric"
        description={KEY_INSTRUCTORS_ONLY}
        actions={
          <div className="flex flex-wrap items-center gap-3">
            <VersionChoice
              versions={versions}
              value={version}
              onChange={setChosen}
            />
            <Button
              type="button"
              variant="outline"
              onClick={() => window.print()}
            >
              <Printer aria-hidden="true" />
              Print
            </Button>
          </div>
        }
      />
      {/* The route's shell does not scroll, so the key scrolls here. */}
      <div
        className="min-h-0 flex-1 overflow-y-auto pb-8"
        data-testid="answer-key-scroll"
      >
        <AnswerKeySheet document={preview.document} version={version} />
      </div>
    </div>
  );
}
