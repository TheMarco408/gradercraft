import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { authQuery } from '@/api/auth';
import {
  courseChecksQuery,
  updateCourseChecks,
  type CourseChecksUpdate,
} from '@/api/course-checks';

/** The course's remembered checks, and whether this person may change them. */
export function useCourseChecks() {
  const queryClient = useQueryClient();
  const auth = useQuery(authQuery).data;
  const admin = Boolean(auth && (!auth.enabled || auth.admin));
  const query = useQuery(courseChecksQuery);
  const update = useMutation({
    mutationFn: (patch: CourseChecksUpdate) => updateCourseChecks(patch),
    onSuccess: async (checks) => {
      queryClient.setQueryData(courseChecksQuery.queryKey, checks);
      await queryClient.invalidateQueries({
        queryKey: courseChecksQuery.queryKey,
      });
    },
  });
  return { checks: query.data, admin, update, isPending: query.isPending };
}
