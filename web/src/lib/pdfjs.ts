/**
 * The one place the app loads PDF.js from. It is the "legacy" build: the
 * desktop window uses the system's own web engine, which can be older than a
 * current browser and lack functions the modern build draws pages with. That
 * build then opens a PDF but leaves every page blank.
 */
import { GlobalWorkerOptions } from 'pdfjs-dist/legacy/build/pdf.mjs';
import workerUrl from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';

GlobalWorkerOptions.workerSrc = workerUrl;

export { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs';
export type {
  PDFDocumentLoadingTask,
  PDFDocumentProxy,
  PDFPageProxy,
  RenderTask,
} from 'pdfjs-dist/legacy/build/pdf.mjs';
