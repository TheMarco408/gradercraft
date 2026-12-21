/** Who may change what every paper is graded against, shared by the pages that edit the answer key. */
import { useQuery } from '@tanstack/react-query';
import { authQuery, isInstructor } from '@/api/auth';

/** What a grader is told where an answer-key page would otherwise be an editor. */
export const KEY_INSTRUCTORS_ONLY =
  'Only instructors can change the answer key.';

/** Whether this person may change the answer key, its rubric, versions,
 * template and outline: instructors only (and the owner, who is always one).
 * Graders grade with the key they are given; the server refuses their edits. */
export function useCanChangeKey() {
  return isInstructor(useQuery(authQuery).data);
}
