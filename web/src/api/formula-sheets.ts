/** The formula sheet, a PDF printed at the very end of an assignment. */
import { client, readData, workspaceUrl } from './client';

/** Keep the PDF for the course; returns its answer-key path and page count. */
export async function uploadFormulaSheet(file: File) {
  return readData(
    await client.POST('/api/formula-sheets', {
      params: { query: { filename: file.name || 'formulas.pdf' } },
      body: file,
      // Sent as the file's own bytes, not as JSON.
      bodySerializer: (body: Blob) => body,
      headers: { 'Content-Type': 'application/octet-stream' },
    })
  );
}

/** Where the browser opens a stored formula sheet (`assets/<name>.pdf`). */
export function formulaSheetUrl(src: string) {
  return workspaceUrl(
    `/api/assets/${encodeURIComponent(src.slice('assets/'.length))}`
  );
}
