import { client, readData, workspaceUrl } from './client';
import type { components } from './schema';

export type QAImage = components['schemas']['QAImage'];
export type QACode = components['schemas']['QACode'];

/** Keep a picture for a question; the server returns its answer-key path. */
export async function uploadQuestionImage(file: File) {
  return readData(
    await client.POST('/api/question-images', {
      params: { query: { filename: file.name || 'pasted.png' } },
      body: file,
      bodySerializer: (body: Blob) => body,
      headers: { 'Content-Type': 'application/octet-stream' },
    })
  );
}

/** Where the browser shows an answer key's picture, or null when the
 * picture isn't one of the course's (a path typed in Markdown, say). */
export function questionImageUrl(src: string) {
  if (!src.startsWith('assets/')) return null;
  const name = src.slice('assets/'.length);
  if (!name || name.includes('/')) return null;
  return workspaceUrl(`/api/assets/${encodeURIComponent(name)}`);
}
