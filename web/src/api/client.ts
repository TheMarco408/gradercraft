/**
 * The typed connection to the server's API, its errors, and uploads. It also
 * counts the changes still being sent, so the app is not restarted under them.
 */
import createClient from 'openapi-fetch';
import type { paths } from './schema';
import {
  parseValidationLocation,
  type ValidationLocation,
} from '@/lib/validation-source-line';

function serverMessage(body: unknown): string | undefined {
  if (!body || typeof body !== 'object' || !('detail' in body)) return;
  const { detail } = body;
  if (typeof detail === 'string') return detail.trim() || undefined;
  if (Array.isArray(detail)) {
    const messages = detail.flatMap((issue: unknown) =>
      issue &&
      typeof issue === 'object' &&
      'msg' in issue &&
      typeof issue.msg === 'string' &&
      issue.msg.trim()
        ? [issue.msg.trim()]
        : []
    );
    return messages.join('\n') || undefined;
  }
}

function fieldMessages(body: unknown): Partial<Record<string, string>> {
  if (!body || typeof body !== 'object' || !('detail' in body)) return {};
  if (!Array.isArray(body.detail)) return {};
  const issues: unknown[] = body.detail;
  const fields: Partial<Record<string, string>> = {};
  for (const issue of issues) {
    if (
      issue &&
      typeof issue === 'object' &&
      'loc' in issue &&
      Array.isArray(issue.loc) &&
      issue.loc[0] === 'body' &&
      typeof issue.loc[1] === 'string' &&
      'msg' in issue &&
      typeof issue.msg === 'string'
    )
      fields[issue.loc[1]] ??= issue.msg.trim();
  }
  return fields;
}

export class ApiError extends Error {
  readonly status: number;
  readonly location: ValidationLocation | null;
  readonly fields: Partial<Record<string, string>>;
  /** Who a question is assigned to, when a grade save was refused for that. */
  readonly assignedTo: string | null;
  /** The case a refusal names for the app to act on (for example
   * `no_text_pdf`), so no code depends on a message's wording. */
  readonly code: string | null;

  constructor(status: number, body?: unknown) {
    super(serverMessage(body) ?? `Request failed with status ${status}.`);
    this.name = 'ApiError';
    this.status = status;
    this.fields = fieldMessages(body);
    this.assignedTo =
      body &&
      typeof body === 'object' &&
      'assigned_to' in body &&
      typeof body.assigned_to === 'string'
        ? body.assigned_to
        : null;
    this.code =
      body &&
      typeof body === 'object' &&
      'code' in body &&
      typeof body.code === 'string'
        ? body.code
        : null;
    this.location = parseValidationLocation(
      body && typeof body === 'object' && 'location' in body
        ? body.location
        : null
    );
  }
}

export class NetworkError extends Error {
  constructor(cause: unknown) {
    super('Could not reach the server. Check your connection and try again.', {
      cause,
    });
    this.name = 'NetworkError';
  }
}

export const workspaceBase =
  window.location.pathname.match(/^\/courses\/[^/]+(?=\/|$)/)?.[0] ?? '';

export function workspaceUrl(path: string) {
  return workspaceBase + path;
}

let writes = 0;
const writeListeners = new Set<() => void>();

function countWrites(change: 1 | -1) {
  writes += change;
  for (const listener of writeListeners) listener();
}

/** Whether a request that can change something has not been answered yet. */
export function writesInFlight() {
  return writes > 0;
}

/** Call `listener` whenever that may have changed; returns how to stop. */
export function subscribeToWrites(listener: () => void) {
  writeListeners.add(listener);
  return () => {
    writeListeners.delete(listener);
  };
}

/** Reading changes nothing, and asking for an update is not the user's work. */
function isWrite(request: Request) {
  return (
    !['GET', 'HEAD'].includes(request.method) &&
    !new URL(request.url).pathname.startsWith('/api/help/update')
  );
}

function makeClient(baseUrl: string) {
  const instance = createClient<paths>({
    baseUrl,
    fetch: async (request) => {
      const write = isWrite(request);
      if (write) countWrites(1);
      try {
        return await globalThis.fetch(request);
      } catch (error) {
        if (request.signal.aborted) throw error;
        if (error instanceof TypeError) throw new NetworkError(error);
        throw error;
      } finally {
        if (write) countWrites(-1);
      }
    },
  });

  instance.use({
    async onResponse({ request, response }) {
      if (response.ok) return;
      // Decode errors before openapi-fetch parses the body.
      const body: unknown = await response.json().catch((error: unknown) => {
        if (request.signal.aborted) throw error;
        return undefined;
      });
      throw new ApiError(response.status, body);
    },
  });

  return instance;
}

export const client = makeClient(window.location.origin + workspaceBase);
export const serverClient = makeClient(window.location.origin);

/** Require data from a successful client request; bodyless operations skip this. */
export function readData<T>({ data }: { data?: T }): T {
  if (data === undefined)
    throw new Error('The server returned an empty response. Try again.');
  return data;
}

/** POST or PUT a PDF as the raw request body, reporting upload progress. */
export function uploadPdf<T>(
  method: 'POST' | 'PUT',
  path: string,
  file: File,
  progress?: (percent: number) => void
): Promise<T> {
  return uploadFile(
    method,
    workspaceUrl(path),
    file,
    'application/pdf',
    progress
  );
}

/** Send a file as the raw request body to `url`, reporting upload progress. */
export function uploadFile<T>(
  method: 'POST' | 'PUT',
  url: string,
  file: File,
  contentType: string,
  progress?: (percent: number) => void
): Promise<T> {
  return new Promise((resolve, reject) => {
    const request = new XMLHttpRequest();
    request.open(method, url);
    request.setRequestHeader('Content-Type', contentType);
    request.responseType = 'json';
    request.upload.onprogress = (event) => {
      if (event.lengthComputable && progress)
        progress(Math.round((event.loaded / event.total) * 100));
    };
    request.onerror = () =>
      reject(
        new Error(
          'Upload interrupted. Retry this file; completed uploads are preserved.'
        )
      );
    request.onload = () => {
      if (request.status >= 200 && request.status < 300)
        return resolve(request.response as T);
      reject(new ApiError(request.status, request.response));
    };
    // `loadend` follows success, failure and cancelling alike.
    request.onloadend = () => countWrites(-1);
    request.send(file);
    countWrites(1);
  });
}
