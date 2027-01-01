/**
 * Draws one page of an open PDF. The Outline and Mark answers windows draw
 * boxes over these pages; the full paper on the Grade page only shows them.
 */
import { useEffect, useRef, useState } from 'react';
import type { PDFDocumentProxy, RenderTask } from '@/lib/pdfjs';
import { ErrorAlert } from './error-alert';

/**
 * Draws one page over its parent element, which must be positioned and have
 * the page's shape. Nothing is drawn until the page is near the visible part,
 * and it is drawn again, sharp, when its width changes. `failure` is the
 * message shown when the page cannot be drawn.
 */
export function PdfPageCanvas({
  pdf,
  page,
  failure,
}: {
  pdf: PDFDocumentProxy;
  page: number;
  failure: string;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [width, setWidth] = useState(0);
  const [visible, setVisible] = useState(false);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    const element = canvas.current?.parentElement;
    if (!element) return;
    let timer: number | undefined;
    const resize = new ResizeObserver(([entry]) => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setWidth(entry.contentRect.width), 120);
    });
    const intersection = new IntersectionObserver(
      ([entry]) => entry.isIntersecting && setVisible(true),
      { rootMargin: '600px 0px' }
    );
    resize.observe(element);
    intersection.observe(element);
    setWidth(element.getBoundingClientRect().width);
    return () => {
      window.clearTimeout(timer);
      resize.disconnect();
      intersection.disconnect();
    };
  }, []);

  useEffect(() => {
    const element = canvas.current;
    if (!element || !visible || width <= 0) return;
    let active = true;
    let task: RenderTask | undefined;
    void (async () => {
      const source = await pdf.getPage(page);
      if (!active) return;
      const natural = source.getViewport({ scale: 1 });
      const viewport = source.getViewport({ scale: width / natural.width });
      // At high zoom keep each page's bitmap under about 4096 px wide.
      const density = Math.min(
        window.devicePixelRatio || 1,
        2,
        Math.max(1, 4096 / viewport.width)
      );
      const next = document.createElement('canvas');
      next.width = Math.ceil(viewport.width * density);
      next.height = Math.ceil(viewport.height * density);
      task = source.render({
        canvas: next,
        viewport,
        transform: [density, 0, 0, density, 0, 0],
      });
      await task.promise;
      if (!active) return;
      element.width = next.width;
      element.height = next.height;
      element.getContext('2d')?.drawImage(next, 0, 0);
      setFailed(false);
    })().catch(() => {
      // A cancelled drawing is not active any more.
      if (active) setFailed(true);
    });
    return () => {
      active = false;
      task?.cancel();
    };
  }, [pdf, page, width, visible]);

  return (
    <>
      <canvas
        ref={canvas}
        aria-hidden="true"
        className="absolute inset-0 size-full"
      />
      {failed && (
        <ErrorAlert error={failure} className="absolute inset-x-2 top-2" />
      )}
    </>
  );
}
