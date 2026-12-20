import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { authQuery } from '@/api/auth';
import {
  coursePointsQuery,
  updateCoursePoints,
  type CoursePointsUpdate,
} from '@/api/course-points';

/** The course's point defaults, and whether this person may change them. */
export function useCoursePoints() {
  const queryClient = useQueryClient();
  const auth = useQuery(authQuery).data;
  const admin = Boolean(auth && (!auth.enabled || auth.admin));
  const query = useQuery(coursePointsQuery);
  const update = useMutation({
    mutationFn: (patch: CoursePointsUpdate) => updateCoursePoints(patch),
    onSuccess: async (points) => {
      queryClient.setQueryData(coursePointsQuery.queryKey, points);
      await queryClient.invalidateQueries({
        queryKey: coursePointsQuery.queryKey,
      });
    },
  });
  return { points: query.data, admin, update, isPending: query.isPending };
}
