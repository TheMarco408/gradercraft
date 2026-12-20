import type { QueryClient } from '@tanstack/react-query';
import { courseChecksQuery } from '@/api/course-checks';
import { findAnswerAreas, type AssignmentOutline } from '@/api/outline';

/** Run the search and put the result (status `finding`) where the page reads it. */
export async function startFindingAreas(
  queryClient: QueryClient,
  assignmentId: string,
  version: string
) {
  const next = await findAnswerAreas(assignmentId, version);
  queryClient.setQueryData(
    ['assignments', assignmentId, 'outline', version],
    next
  );
  await queryClient.invalidateQueries({
    queryKey: ['assignments', assignmentId, 'outline'],
  });
  return next;
}

/**
 * What to do after a teacher's own template arrives, following the course choice.
 * A PDF GraderCraft printed is already being read by its labels (the server
 * starts that at upload), so it shows as an area check and nothing is asked.
 */
export async function areasAfterTemplate(
  queryClient: QueryClient,
  outline: AssignmentOutline
): Promise<'ask' | 'find' | 'none'> {
  if (!outline.can_find_areas || outline.area_check) return 'none';
  const checks = await queryClient
    .fetchQuery({ ...courseChecksQuery, staleTime: 0 })
    .catch(() => null);
  const choice = checks?.answer_areas ?? 'ask';
  return choice === 'draw' ? 'none' : choice;
}
