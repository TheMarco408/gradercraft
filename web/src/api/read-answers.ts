import { queryOptions } from '@tanstack/react-query';
import { client, readData } from './client';
import type { components } from './schema';

export type ReadJob = components['schemas']['ReadJob'];
export type ReadPlan = components['schemas']['ReadPlan'];
export type AnswerReader = components['schemas']['ReadAnswersInput']['reader'];

export function readingActive(job: ReadJob | null | undefined) {
  return (
    job?.status === 'starting' ||
    job?.status === 'running' ||
    job?.status === 'cancelling'
  );
}

export function readAnswersJobQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'read-answers'],
    queryFn: async ({ signal }) =>
      (
        await client.GET('/api/assignments/{assignment_id}/read-answers', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ).data ?? null,
    refetchInterval: (query) =>
      readingActive(query.state.data) ? 1000 : false,
  });
}

export async function planReadAnswers(assignmentId: string) {
  return readData(
    await client.GET('/api/assignments/{assignment_id}/read-answers/plan', {
      params: { path: { assignment_id: assignmentId } },
    })
  );
}

export async function startReadAnswers(
  assignmentId: string,
  reader: AnswerReader,
  sendToCloud: boolean
) {
  return readData(
    await client.POST('/api/assignments/{assignment_id}/read-answers', {
      params: { path: { assignment_id: assignmentId } },
      body: { reader, send_to_cloud: sendToCloud },
    })
  );
}

export async function cancelReadAnswers(assignmentId: string) {
  await client.POST('/api/assignments/{assignment_id}/read-answers/cancel', {
    params: { path: { assignment_id: assignmentId } },
  });
}

export async function dismissReadAnswers(assignmentId: string) {
  await client.DELETE('/api/assignments/{assignment_id}/read-answers', {
    params: { path: { assignment_id: assignmentId } },
  });
}
