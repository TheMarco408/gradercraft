/** Who may create an assignment, shared by the assignments page and the new-assignment page. */
import { useQuery } from '@tanstack/react-query';
import { authQuery, isInstructor } from '@/api/auth';

/** What a grader is told where the way to create an assignment would be. */
export const CREATE_INSTRUCTORS_ONLY =
  'Only instructors can create assignments.';

/** Whether this person may create an assignment (new, from a template, from a
 * folder, or a copy of another): instructors only (and the owner, who is
 * always one). Graders grade the assignments an instructor sets up; the
 * server refuses their attempts too. */
export function useCanCreateAssignment() {
  return isInstructor(useQuery(authQuery).data);
}
