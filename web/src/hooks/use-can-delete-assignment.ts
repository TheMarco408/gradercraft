/** Who may delete an assignment, shared by the assignment list and the assignment page. */
import { useQuery } from '@tanstack/react-query';
import { authQuery, isInstructor } from '@/api/auth';

/** Whether this person may delete an assignment: instructors only, because
 * the scans and grades go with it and cannot be brought back. */
export function useCanDeleteAssignment() {
  return isInstructor(useQuery(authQuery).data);
}
