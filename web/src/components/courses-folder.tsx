/**
 * This computer → Courses folder: how many courses are in the folder new
 * courses go in, the space they use, course folders that are not on the course
 * list, and a button that opens the folder. It never deletes anything: an
 * unlisted folder may still hold a course the teacher wants.
 */
import { useMutation, useQuery } from '@tanstack/react-query';
import { FolderOpen } from 'lucide-react';
import {
  coursesFolderQuery,
  showCoursesFolder,
  type CoursesFolder,
} from '@/api/help';
import { serverInfoQuery } from '@/api/server';
import { ErrorAlert } from '@/components/error-alert';
import { Button } from '@/components/ui/button';
import { formatBytes } from '@/lib/help-format';

/** "2 courses here use 75 MB. 1 more course is kept in another place." */
function summary({ courses, courses_bytes, elsewhere }: CoursesFolder) {
  const here =
    courses === 0
      ? 'No courses here yet.'
      : `${courses} ${courses === 1 ? 'course here uses' : 'courses here use'} ${formatBytes(courses_bytes)}.`;
  if (elsewhere === 0) return here;
  return `${here} ${elsewhere} ${courses === 0 ? '' : 'more '}${elsewhere === 1 ? 'course is' : 'courses are'} kept in another place.`;
}

/** The lines below the Courses folder check, for the person at this computer. */
export function CoursesFolderDetails() {
  const server = useQuery(serverInfoQuery);
  // Someone away from this computer may not see its folders, so do not ask.
  const found = useQuery({
    ...coursesFolderQuery,
    enabled: Boolean(server.data?.can_open_folders),
  });
  const show = useMutation({ mutationFn: showCoursesFolder });
  if (!server.data?.can_open_folders) return null;
  if (found.error)
    return (
      <ErrorAlert
        title="The courses folder could not be read."
        error={found.error}
      />
    );
  if (!found.data)
    return <p className="text-muted-foreground">Looking in the folder…</p>;
  const { exists, unlisted } = found.data;
  return (
    <div className="grid justify-items-start gap-2">
      <p className="text-muted-foreground">{summary(found.data)}</p>
      {unlisted.length > 0 && (
        <div className="grid gap-1">
          <p>
            {unlisted.length === 1
              ? '1 course folder here is not on your course list. It may be left over, or hold a course you still want. Look inside before you delete it.'
              : `${unlisted.length} course folders here are not on your course list. They may be left over, or hold courses you still want. Look inside before you delete one.`}
          </p>
          {/* Scrolls when long, so many folders do not bury the other checks. */}
          <ul
            className="max-h-40 list-disc overflow-y-auto pl-5 text-muted-foreground"
            aria-label="Course folders not on your course list"
            tabIndex={0}
          >
            {unlisted.map(({ name, bytes }) => (
              <li key={name} className="wrap-anywhere">
                {name} ({formatBytes(bytes)})
              </li>
            ))}
          </ul>
        </div>
      )}
      {/* The folder is made with the first course: until then, nothing to open. */}
      {exists && (
        <Button
          variant="outline"
          size="sm"
          disabled={show.isPending}
          onClick={() => show.mutate()}
        >
          <FolderOpen aria-hidden="true" />
          Open folder
        </Button>
      )}
      {show.error && (
        <ErrorAlert
          title="The folder could not be opened."
          error={show.error}
        />
      )}
    </div>
  );
}
