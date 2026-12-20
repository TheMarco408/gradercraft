import { queryOptions } from '@tanstack/react-query';
import { client, readData, uploadPdf, workspaceUrl } from './client';
import type { components } from './schema';

export type StylePage = components['schemas']['StylePage'];
export type NewAssignmentStyle = components['schemas']['NewAssignmentStyle'];
export type BuiltHeader = components['schemas']['BuiltHeaderModel'];
export type HeaderRow = components['schemas']['HeaderRowModel'];
export type PageFooter = components['schemas']['PageFooterModel'];
export type FontFamily = components['schemas']['NewAssignmentStyle']['font'];
export type StylePreviewBody = components['schemas']['StylePreview'];
export type StyleBox = components['schemas']['StyleBoxModel'];

async function fetchAssignmentStyles(signal?: AbortSignal) {
  return readData(await client.GET('/api/assignment-styles', { signal }));
}

export type AssignmentStyle = Awaited<
  ReturnType<typeof fetchAssignmentStyles>
>[number];

export const assignmentStylesQuery = queryOptions({
  queryKey: ['assignment-styles'],
  queryFn: ({ signal }) => fetchAssignmentStyles(signal),
});

/** Keep page 1 of a blank assignment on the server, ready to mark. */
export function uploadStylePage(
  file: File,
  progress?: (percent: number) => void
) {
  return uploadPdf<StylePage>(
    'POST',
    '/api/assignment-styles/pages',
    file,
    progress
  );
}

export async function createAssignmentStyle(style: NewAssignmentStyle) {
  return readData(await client.POST('/api/assignment-styles', { body: style }));
}

export async function importAssignmentStyle(file: File) {
  return readData(
    await client.POST('/api/assignment-styles/import', {
      body: file,
      bodySerializer: (body: Blob) => body,
      headers: { 'Content-Type': 'application/json' },
    })
  );
}

export async function deleteAssignmentStyle(styleId: string) {
  await client.DELETE('/api/assignment-styles/{style_id}', {
    params: { path: { style_id: styleId } },
  });
}

export function exportAssignmentStyleUrl(styleId: string) {
  return workspaceUrl(
    `/api/assignment-styles/${encodeURIComponent(styleId)}/export`
  );
}

export function stylePageUrl(pageUrl: string) {
  return workspaceUrl(pageUrl);
}

export type AnswerBoxes = components['schemas']['AnswerBoxModel'];

export async function updateAssignmentStyle(
  styleId: string,
  update: {
    name: string;
    boxes: AnswerBoxes;
    font?: FontFamily;
    built_header?: BuiltHeader | null;
  }
) {
  return readData(
    await client.PUT('/api/assignment-styles/{style_id}', {
      params: { path: { style_id: styleId } },
      body: update,
    })
  );
}

export const starterHeaderQuery = queryOptions({
  queryKey: ['assignment-styles', 'starter-header'],
  queryFn: async ({ signal }) =>
    readData(
      await client.GET('/api/assignment-styles/starter-header', { signal })
    ),
  staleTime: Infinity,
});

/** Draw an unsaved style on a sample assignment. */
export async function previewAssignmentStyle(
  body: StylePreviewBody,
  signal?: AbortSignal
): Promise<Blob> {
  return readData(
    await client.POST('/api/assignment-styles/preview', {
      body,
      signal,
      parseAs: 'blob',
    })
  );
}
