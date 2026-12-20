import { lazy, Suspense, useEffect, useState } from 'react';
import { LoaderCircle } from 'lucide-react';
import {
  previewAssignmentStyle,
  type StylePreviewBody,
} from '@/api/assignment-styles';
import { errorMessage } from '@/lib/error-message';
import { PaneLoading } from './loading';

// Lazy load since pdf.js is not needed until a preview exists.
const AssignmentPdfViewer = lazy(() => import('./assignment-pdf-viewer'));

const PREVIEW_DELAY_MS = 500;

/**
 * Draw `body` on a sample assignment once typing stops. Stale requests are
 * cancelled, and the last good PDF stays until a newer one arrives.
 */
export function useStylePreview(body: StylePreviewBody | null) {
  const [pdf, setPdf] = useState<Blob | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const key = body ? JSON.stringify(body) : '';

  useEffect(() => {
    if (!key) return;
    const request = JSON.parse(key) as StylePreviewBody;
    const controller = new AbortController();
    const timer = setTimeout(() => {
      setBusy(true);
      previewAssignmentStyle(request, controller.signal)
        .then((blob) => {
          if (controller.signal.aborted) return;
          setPdf(blob);
          setError('');
          setBusy(false);
        })
        .catch((cause: unknown) => {
          if (controller.signal.aborted) return;
          setError(errorMessage(cause, 'Could not draw the preview.'));
          setBusy(false);
        });
    }, PREVIEW_DELAY_MS);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [key]);

  return { pdf, busy, error };
}

/** The sample assignment PDF, kept visible while a newer one loads. */
export function StylePreview({
  pdf,
  busy,
}: {
  pdf: Blob | null;
  busy: boolean;
}) {
  return (
    <section className="grid content-start gap-2" aria-label="Preview">
      <div className="flex items-center gap-2">
        <h3 className="text-sm font-medium">Preview</h3>
        <p
          role="status"
          className="flex items-center gap-1 text-xs text-muted-foreground"
        >
          {busy && (
            <>
              <LoaderCircle
                aria-hidden="true"
                className="size-3 motion-safe:animate-spin"
              />
              Updating…
            </>
          )}
        </p>
      </div>
      {pdf ? (
        <Suspense fallback={<PaneLoading label="Loading PDF viewer…" />}>
          <AssignmentPdfViewer blob={pdf} />
        </Suspense>
      ) : (
        <p className="text-sm text-muted-foreground">
          {busy ? 'Drawing the preview…' : 'The preview appears here.'}
        </p>
      )}
    </section>
  );
}
