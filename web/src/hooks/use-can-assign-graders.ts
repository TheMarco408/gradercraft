/** Who may divide grading between graders. */
import { useQuery } from '@tanstack/react-query';
import { authQuery } from '@/api/auth';

/** Whether this person assigns graders: an instructor, with sign-in on. */
export function useCanAssignGraders() {
  const auth = useQuery(authQuery).data;
  return Boolean(auth?.enabled && auth.role === 'instructor');
}
