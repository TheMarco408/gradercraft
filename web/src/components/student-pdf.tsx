/**
 * The PDF students get, drawn by the server from the answer key as it is now
 * (saved or not), with its download button. Clicking a question on the page
 * edits it, when the key can be changed. Shown by Page setup's "See printed
 * pages", and beside the questions of a new assignment.
 */
import { ErrorAlert } from '@/components/error-alert';
import { lazy, Suspense, useEffect } from 'react';
import { LoaderCircle } from 'lucide-react';
import type { QAPreview } from '@/api/queries';
import { useAssignmentPdf } from '@/hooks/use-assignment-pdf';
import { PaneLoading } from './loading';
import { PreviewEditOverlay } from './preview-edit-overlay';
import { PdfActionButton } from './pdf-action-button';
import { Button } from './ui/button';

// Loaded only when needed: the PDF viewer is large.
const AssignmentPdfViewer = lazy(() => import('./assignment-pdf-viewer'));

export function StudentPdf({
  source,
  preview,
  version,
  current: sourceCurrent,
  blocked = false,
  savedAssignment,
  styleId,
  onEditSource,
}: {
  source: string;
  preview: QAPreview;
  /** The version to print; 'A' for an assignment without versions. */
  version: string;
  /** Whether `preview` was read from `source` and it has no errors. */
  current: boolean;
  blocked?: boolean;
  savedAssignment?: { id: string; source: string };
  /** The style the assignment is printed with, when it has one. */
  styleId?: string | null;
  /** Set to let the page be clicked to edit; receives the new source. */
  onEditSource?: (qaMarkdown: string) => void;
}) {
  const versioned = !!preview.document.versions?.length;
  // While nothing changed, the server draws the saved key, which it can do
  // without being sent the text.
  const savedId =
    savedAssignment?.source === source ? savedAssignment.id : undefined;
  const { pdf, url, update, busy, current, error } = useAssignmentPdf(
    source,
    version,
    savedId,
    styleId
  );
  const ready = sourceCurrent && !blocked;
  const currentPdf = ready && current;
  // Draw it without being asked: when the view opens and after each change.
  // A failed drawing waits for "Try again" instead of repeating.
  useEffect(() => {
    if (ready && !busy && !current && !error) void update();
    // `update` is a new function on every render, so it is not a dependency.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready, busy, current, error, source, version]);
  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-4">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <PdfActionButton
          url={currentPdf ? url : undefined}
          filename={
            versioned
              ? `assignment-${version.replace(/[^a-zA-Z0-9_-]/g, '_')}.pdf`
              : 'assignment.pdf'
          }
        />
        <p role="status" className="text-sm text-muted-foreground">
          {busy ? (
            <span className="flex items-center gap-2">
              <LoaderCircle
                className="size-4 motion-safe:animate-spin"
                aria-hidden="true"
              />
              Making the PDF…
            </span>
          ) : !sourceCurrent ? (
            'Fix the error in the editor to see the PDF.'
          ) : currentPdf && pdf?.layout ? (
            `${pdf.layout.pages} ${pdf.layout.pages === 1 ? 'page' : 'pages'} per student`
          ) : (
            ''
          )}
        </p>
      </div>
      {error && (
        <ErrorAlert error={error}>
          <Button type="button" variant="outline" onClick={() => void update()}>
            Try again
          </Button>
        </ErrorAlert>
      )}
      {!!preview.warnings.length && (
        <ul className="space-y-1 border-s-2 ps-3 text-sm">
          {preview.warnings.map((warning) => (
            <li key={warning}>{warning}</li>
          ))}
        </ul>
      )}
      {pdf && url && (
        <Suspense fallback={<PaneLoading label="Loading PDF viewer…" />}>
          <AssignmentPdfViewer
            key={pdf.version}
            blob={pdf.blob}
            overlay={
              onEditSource && currentPdf && pdf.layout
                ? (page) => (
                    <PreviewEditOverlay
                      page={page}
                      layout={pdf.layout!}
                      preview={preview}
                      version={version}
                      source={source}
                      styleId={styleId}
                      onSourceChange={onEditSource}
                    />
                  )
                : undefined
            }
          />
        </Suspense>
      )}
    </div>
  );
}
