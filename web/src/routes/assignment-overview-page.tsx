/**
 * Answers & rubric: where the answers and rubrics of an assignment are
 * written, and its questions too when the teacher uploaded the PDF. A person
 * who may not change the key (a grader) reads the same key as a clean,
 * printable page instead.
 */
import { useState } from 'react';
import { Printer } from 'lucide-react';
import { AnswerKeySheet } from '@/components/answer-key-sheet';
import { AnswerKeyEditor } from '@/components/answer-key-editor';
import { useAnswerKey, type AnswerKeyData } from '@/hooks/use-answer-key';
import { PageHeading } from '@/components/page-heading';
import { Button } from '@/components/ui/button';
import { VersionChoice } from '@/components/version-choice';
import {
  KEY_INSTRUCTORS_ONLY,
  useCanChangeKey,
} from '@/hooks/use-can-change-key';

type Data = AnswerKeyData;

export default function AssignmentOverviewPage({ data }: { data: Data }) {
  const key = useAnswerKey(data);
  const canChange = useCanChangeKey();
  if (!canChange) return <ReadOnlyKey preview={key.qa} />;
  return (
    <AnswerKeyEditor
      data={data}
      // The questions of a paper the teacher uploaded are edited here too.
      view={data.outline.versions_with_own_pdf?.length ? 'full' : 'answers'}
    />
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
