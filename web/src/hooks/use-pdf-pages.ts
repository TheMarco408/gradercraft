/**
 * Opening a PDF and fitting its pages to a width, for every view that shows
 * pages: Outline, Mark answers and the full paper on the Grade page.
 * `PdfPageCanvas` draws the pages.
 *
 * Importing this file brings the PDF reader with it, which is large, so
 * import it only from parts of the app that are loaded when needed.
 */
import { useEffect, useState, type RefObject } from 'react';
import {
  getDocument,
  type PDFDocumentLoadingTask,
  type PDFDocumentProxy,
} from '@/lib/pdfjs';

/**
 * Downloads and opens the PDF at `url`. `pdf` is undefined until every page's
 * size is known. `ratios` holds each page's height divided by its width, and
 * `naturalWidth` is page 1's width at 100% (PDF points as CSS pixels).
 *
 * When `url` changes, the old document stays until the new one is open. Give
 * the component a `key` where the old pages must not be seen any more.
 */
export function usePdfPages(url: string) {
  const [pdf, setPdf] = useState<PDFDocumentProxy>();
  const [ratios, setRatios] = useState<number[]>([]);
  const [naturalWidth, setNaturalWidth] = useState(0);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let active = true;
    let loading: PDFDocumentLoadingTask | undefined;
    void (async () => {
      const response = await fetch(url);
      if (!response.ok) throw new Error(`status ${response.status}`);
      const task = getDocument({ data: await response.arrayBuffer() });
      loading = task;
      const loaded = await task.promise;
      const sizes = await Promise.all(
        Array.from({ length: loaded.numPages }, async (_, index) => {
          const page = await loaded.getPage(index + 1);
          const viewport = page.getViewport({ scale: 1 });
          return [viewport.width, viewport.height / viewport.width] as const;
        })
      );
      if (!active) return void task.destroy();
      setNaturalWidth(sizes[0]?.[0] ?? 0);
      setRatios(sizes.map(([, ratio]) => ratio));
      setPdf(loaded);
    })().catch(() => {
      if (active) setFailed(true);
    });
    return () => {
      active = false;
      void loading?.destroy();
    };
  }, [url]);

  return { pdf, ratios, naturalWidth, failed };
}

/**
 * The scale at which the pages fill the width of `pages`, the element around
 * them. `zoom` 0 means the pages are fitted. The width is measured only then,
 * so a zoomed page keeps "Fit" meaning the width the pane had before.
 */
export function useFitScale(
  pages: RefObject<HTMLElement | null>,
  zoom: number,
  pdf: PDFDocumentProxy | undefined,
  naturalWidth: number
) {
  const [fitWidth, setFitWidth] = useState(0);
  useEffect(() => {
    const element = pages.current;
    if (!element || zoom !== 0) return;
    const resize = new ResizeObserver(([entry]) =>
      setFitWidth(entry.contentRect.width)
    );
    // Also reports the width it starts with, before the page is painted.
    resize.observe(element);
    return () => resize.disconnect();
    // `pdf` is listed because the element only exists once it is open.
  }, [pages, zoom, pdf]);
  return naturalWidth && fitWidth ? fitWidth / naturalWidth : 1;
}
