import { client, readData } from './client';

/** Copy an assignment's answer key, template and settings as a new assignment. */
export async function duplicateAssignment(assignmentId: string, title: string) {
  return readData(
    await client.POST('/api/assignments/{assignment_id}/duplicate', {
      params: { path: { assignment_id: assignmentId } },
      body: { title },
    })
  );
}

export function copyTitle(title: string) {
  return `${title} (copy)`;
}
