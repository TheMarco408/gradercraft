import { errorMessage } from '@/lib/error-message';
import { useEffect, useRef, useState } from 'react';
import {
  previewAssignmentLayout,
  previewAssignmentPdf,
  savedAssignmentPdf,
  type AssignmentLayout,
} from '@/api/queries';

type Snapshot = {
  source: string;
  version: string;
  assignmentId?: string;
  styleId?: string | null;
};

/** Retain the last PDF, but cancel delivery when its source or version changes. */
export function useAssignmentPdf(
  source: string,
  version: string,
  assignmentId?: string,
  styleId?: string | null
) {
  const [pdf, setPdf] = useState<
    Snapshot & { blob: Blob; layout?: AssignmentLayout }
  >();
  const [pending, setPending] = useState<Snapshot>();
  const [failure, setFailure] = useState<Snapshot & { message: string }>();
  const request = useRef<AbortController | null>(null);
  const [download, setDownload] = useState<{ blob: Blob; url: string }>();
  const key = JSON.stringify([source, version, assignmentId, styleId]);
  const [seenKey, setSeenKey] = useState(key);
  if (seenKey !== key) {
    // Adjust state while rendering: a changed source or version drops the pending request.
    setSeenKey(key);
    setPending(undefined);
  }

  useEffect(() => {
    return () => {
      request.current?.abort();
      request.current = null;
    };
  }, [key]);

  // The object URL is made in the effect, not with the PDF: a retained page
  // (Workspace keeps pages in <Activity>) runs this cleanup when it hides and
  // the effect again when it shows, so the URL must be re-created then.
  useEffect(() => {
    if (!pdf) return;
    const next = URL.createObjectURL(pdf.blob);
    // oxlint-disable-next-line react/set-state-in-effect -- see above
    setDownload({ blob: pdf.blob, url: next });
    return () => URL.revokeObjectURL(next);
  }, [pdf]);

  const matches = (snapshot: Snapshot | undefined) =>
    snapshot?.source === source &&
    snapshot.version === version &&
    snapshot.assignmentId === assignmentId &&
    (snapshot.styleId ?? null) === (styleId ?? null);

  async function update() {
    request.current?.abort();
    const controller = new AbortController();
    request.current = controller;
    setPending({ source, version, assignmentId, styleId });
    setFailure(undefined);
    try {
      // The layout only adds click-to-edit; the PDF shows without it.
      const layout = previewAssignmentLayout(
        source,
        version,
        controller.signal,
        styleId
      ).catch(() => undefined);
      const blob = assignmentId
        ? await savedAssignmentPdf(assignmentId, version, controller.signal)
        : await previewAssignmentPdf(
            source,
            version,
            controller.signal,
            styleId
          );
      const boxes = await layout;
      if (!controller.signal.aborted)
        setPdf({ source, version, assignmentId, styleId, blob, layout: boxes });
    } catch (error) {
      if (!controller.signal.aborted)
        setFailure({
          source,
          version,
          assignmentId,
          styleId,
          message: errorMessage(
            error,
            'Could not generate the PDF. Try again.'
          ),
        });
    } finally {
      if (request.current === controller) {
        request.current = null;
        setPending(undefined);
      }
    }
  }

  return {
    pdf,
    url: download?.blob === pdf?.blob ? download?.url : undefined,
    update,
    busy: matches(pending),
    current: matches(pdf),
    error: matches(failure) ? failure?.message : undefined,
  };
}
