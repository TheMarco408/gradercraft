import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type CanvasStatus = components['schemas']['CanvasStatus'];
export type CanvasCourse = components['schemas']['CanvasCourseInfo'];
export type CanvasAssignment = components['schemas']['CanvasAssignmentInfo'];
export type CanvasGradesPreview = components['schemas']['CanvasGradesPreview'];
export type GradebookColumn = components['schemas']['GradebookColumnInfo'];
export type GradebookResult = components['schemas']['GradebookResult'];
export type CanvasPostJob = components['schemas']['CanvasPostJob'];
export type CanvasImportJob = components['schemas']['CanvasImportJob'];

type Job = { status: string } | null | undefined;

export function canvasJobActive(job: Job) {
  return (
    job?.status === 'starting' ||
    job?.status === 'running' ||
    job?.status === 'cancelling'
  );
}

const raw = <T>(body: T) => body as unknown as string;

// ---------------------------------------------------------------- connection

export const canvasStatusQuery = queryOptions({
  queryKey: ['canvas'],
  queryFn: async ({ signal }) =>
    readData(await client.GET('/api/canvas', { signal })),
});

export async function connectCanvas(baseUrl: string, token: string) {
  return readData(
    await client.PUT('/api/canvas', { body: { base_url: baseUrl, token } })
  );
}

export async function disconnectCanvas() {
  await client.DELETE('/api/canvas');
}

export const canvasCoursesQuery = queryOptions({
  queryKey: ['canvas', 'courses'],
  queryFn: async ({ signal }) =>
    readData(await client.GET('/api/canvas/courses', { signal })),
  staleTime: 5 * 60_000,
});

export function canvasAssignmentsQuery(courseId: number) {
  return queryOptions({
    queryKey: ['canvas', 'courses', courseId, 'assignments'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/canvas/courses/{course_id}/assignments', {
          params: { path: { course_id: courseId } },
          signal,
        })
      ),
    staleTime: 60_000,
  });
}

// ---------------------------------------------------------------- grades

/** The Canvas assignment grades would go to; lets the preview say what was sent before. */
export type CanvasTarget = { courseId: number; canvasAssignmentId: number };

export function canvasGradesQuery(
  assignmentId: string,
  partial: boolean,
  target?: CanvasTarget | null
) {
  return queryOptions({
    queryKey: [
      'assignments',
      assignmentId,
      'canvas',
      'grades',
      partial,
      target ?? null,
    ],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/canvas/grades', {
          params: {
            path: { assignment_id: assignmentId },
            query: {
              partial,
              ...(target && {
                course_id: target.courseId,
                canvas_assignment_id: target.canvasAssignmentId,
              }),
            },
          },
          signal,
        })
      ),
  });
}

export async function gradebookColumns(assignmentId: string, csv: string) {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/canvas/gradebook/columns',
      {
        params: { path: { assignment_id: assignmentId } },
        body: csv,
        bodySerializer: raw,
        headers: { 'Content-Type': 'text/csv' },
      }
    )
  );
}

export async function fillGradebook(
  assignmentId: string,
  csv: string,
  column: string,
  partial: boolean
) {
  return readData(
    await client.POST('/api/assignments/{assignment_id}/canvas/gradebook', {
      params: {
        path: { assignment_id: assignmentId },
        query: { column, partial },
      },
      body: csv,
      bodySerializer: raw,
      headers: { 'Content-Type': 'text/csv' },
    })
  );
}

// ---------------------------------------------------------------- posting

export function canvasPostJobQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'canvas', 'post'],
    queryFn: async ({ signal }) =>
      (
        await client.GET('/api/assignments/{assignment_id}/canvas/post', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ).data ?? null,
    refetchInterval: (query) =>
      canvasJobActive(query.state.data) ? 1000 : false,
  });
}

export async function startCanvasPost(
  assignmentId: string,
  body: components['schemas']['CanvasPostInput']
) {
  return readData(
    await client.POST('/api/assignments/{assignment_id}/canvas/post', {
      params: { path: { assignment_id: assignmentId } },
      body,
    })
  );
}

export async function cancelCanvasPost(assignmentId: string) {
  await client.POST('/api/assignments/{assignment_id}/canvas/post/cancel', {
    params: { path: { assignment_id: assignmentId } },
  });
}

// ---------------------------------------------------------------- importing

export function canvasImportJobQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'canvas', 'import'],
    queryFn: async ({ signal }) =>
      (
        await client.GET('/api/assignments/{assignment_id}/canvas/import', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ).data ?? null,
    refetchInterval: (query) =>
      canvasJobActive(query.state.data) ? 1000 : false,
  });
}

export async function startCanvasImport(
  assignmentId: string,
  file: File,
  assignmentVersion?: string | null
) {
  return readData(
    await client.POST('/api/assignments/{assignment_id}/canvas/import', {
      params: {
        path: { assignment_id: assignmentId },
        query: assignmentVersion
          ? { assignment_version: assignmentVersion }
          : {},
      },
      body: file,
      bodySerializer: raw,
      headers: { 'Content-Type': 'application/zip' },
    })
  );
}

export async function dismissCanvasImport(assignmentId: string) {
  await client.DELETE('/api/assignments/{assignment_id}/canvas/import', {
    params: { path: { assignment_id: assignmentId } },
  });
}
