/**
 * The Outline page: a teacher draws a box around each question on the
 * assignment's template. It shows the heading, the versions control and how
 * scans split above the editor; full height hides those.
 */
import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { outlineQuery } from '@/api/outline';
import { outlineRoute } from '@/router';
import { OutlineEditor } from '@/components/outline-editor';
import { OutlineVersions } from '@/components/outline-versions';
import { PageHeading } from '@/components/page-heading';
import { ScanSetupSummary } from '@/components/scan-setup-panel';
import {
  KEY_INSTRUCTORS_ONLY,
  useCanChangeKey,
} from '@/hooks/use-can-change-key';
import { useOutlineFullHeight } from '@/stores/outline-full-height';

export default function OutlinePage() {
  const { assignment, outline } = outlineRoute.useLoaderData();
  const { version, areas } = outlineRoute.useSearch();
  const navigate = outlineRoute.useNavigate();
  const canChange = useCanChangeKey();
  const [dirty, setDirty] = useState(false);
  const [changingVersions, setChangingVersions] = useState(false);
  const fullHeight = useOutlineFullHeight((state) => state.fullHeight);
  const query = useQuery({
    ...outlineQuery(assignment.id, version),
    initialData: outline,
    refetchInterval: (current) =>
      current.state.data?.area_check?.status === 'finding' ? 2000 : false,
  });
  const ownPdf = query.data.versions_with_own_pdf?.includes(query.data.version);
  return (
    <>
      {/* Hidden, not removed, in full height: the versions control and the
          scan settings keep what they hold. */}
      <div hidden={fullHeight} className="shrink-0">
        <PageHeading
          className="mb-4"
          title="Outline"
          actions={
            <OutlineVersions
              assignmentId={assignment.id}
              outline={query.data}
              dirty={dirty}
              onVersion={(next) => navigate({ search: { version: next } })}
              onBusyChange={setChangingVersions}
            />
          }
          description={
            query.data.lock && query.data.template
              ? query.data.lock.reason
              : query.data.template
                ? ownPdf
                  ? "Draw a box around each question. Graders see that part of every student's paper."
                  : "Each question has a box. Graders see that part of every student's paper. When the printed page changes, GraderCraft draws the boxes again."
                : 'Start from the PDF students write on.'
          }
        />
        <ScanSetupSummary
          assignmentId={assignment.id}
          templates={[
            query.data.versions.join(','),
            query.data.versions_with_template.join(','),
            query.data.template?.sha256 ?? '',
          ].join('|')}
        />
      </div>
      {canChange ? (
        <OutlineEditor
          key={`${assignment.id}:${version ?? ''}`}
          assignmentId={assignment.id}
          outline={query.data}
          settled={!query.isFetching && !query.isError}
          paused={changingVersions}
          chooseAreas={areas === 'choose'}
          onChooseHandled={() =>
            void navigate({ search: { version }, replace: true })
          }
          onDirtyChange={setDirty}
        />
      ) : (
        // The outline is only an editor: graders see the page's summary above
        // and are told who can change it, rather than failing on save.
        <p role="status" className="text-muted-foreground">
          {KEY_INSTRUCTORS_ONLY}
        </p>
      )}
    </>
  );
}
