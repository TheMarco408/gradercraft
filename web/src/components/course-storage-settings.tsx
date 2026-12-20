import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { FolderOpen, LoaderCircle } from 'lucide-react';
import {
  courseStorageSettingQuery,
  moveCourse,
  setDefaultCourseFolder,
} from '@/api/course-storage';
import { browseFolder } from '@/api/folder-intake';
import { courseStorageQuery } from '@/api/help';
import { serverInfoQuery } from '@/api/server';
import { coursesQuery } from '@/api/workspace';
import { ErrorAlert } from '@/components/error-alert';
import { FolderNotes, useFolderCheck } from '@/components/course-folder-field';
import { SteadyLabel } from '@/components/steady-label';
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';

/** Settings → Course storage: where new courses go, and Move course…. */
export function CourseStorageSettings({
  course,
}: {
  course: { id: string; number: string };
}) {
  const server = useQuery(serverInfoQuery);
  if (!server.data?.can_open_folders) return null;
  return (
    <section
      className="mt-12 grid max-w-xl gap-4 border-t pt-6"
      aria-labelledby="course-storage"
    >
      <div>
        <h2 id="course-storage" className="text-base font-semibold">
          Course storage
        </h2>
        <p className="mt-1 text-sm text-muted-foreground">
          Where courses are kept on this computer.
        </p>
      </div>
      <DefaultFolder />
      <ThisCourse course={course} />
    </section>
  );
}

function DefaultFolder() {
  const queryClient = useQueryClient();
  const setting = useQuery(courseStorageSettingQuery);
  const change = useMutation({
    // "choose" opens the folder window; "default" goes back to ~/GraderCraft.
    mutationFn: async (action: 'choose' | 'default') => {
      if (action === 'default') return setDefaultCourseFolder(null);
      const chosen = await browseFolder(setting.data?.path, 'courses');
      return chosen ? setDefaultCourseFolder(chosen) : undefined;
    },
    onSuccess: (data) => {
      if (data)
        queryClient.setQueryData(courseStorageSettingQuery.queryKey, data);
    },
  });
  return (
    <div className="grid gap-1.5">
      <Label>New courses go in</Label>
      <div className="flex items-center gap-2">
        <p className="min-w-0 flex-1 rounded-md border bg-muted/40 px-3 py-2 text-sm break-all">
          {setting.data?.folder ?? '…'}
        </p>
        <Button
          variant="outline"
          disabled={change.isPending || !setting.data}
          onClick={() => change.mutate('choose')}
        >
          <FolderOpen aria-hidden="true" />
          Change…
        </Button>
        {setting.data && !setting.data.is_default && (
          <Button
            variant="ghost"
            disabled={change.isPending}
            onClick={() => change.mutate('default')}
          >
            Use default
          </Button>
        )}
      </div>
      <p className="text-sm text-muted-foreground">
        Courses already made stay where they are.
      </p>
      <FolderNotes warning={setting.data?.warning} />
      {change.isError && (
        <ErrorAlert
          title="The folder could not be changed."
          error={change.error}
        />
      )}
    </div>
  );
}

function ThisCourse({ course }: { course: { id: string; number: string } }) {
  const queryClient = useQueryClient();
  const storage = useQuery(courseStorageQuery(course.id));
  const [open, setOpen] = useState(false);
  const [folder, setFolder] = useState<string | null>(null);
  const [browseError, setBrowseError] = useState('');
  const check = useFolderCheck(folder, course.id);
  const move = useMutation({
    mutationFn: () => moveCourse(course.id, folder ?? ''),
    onSuccess: async () => {
      setOpen(false);
      await Promise.all([
        queryClient.invalidateQueries({
          queryKey: courseStorageQuery(course.id).queryKey,
        }),
        queryClient.invalidateQueries({ queryKey: coursesQuery.queryKey }),
      ]);
    },
  });
  async function browse() {
    setBrowseError('');
    try {
      const chosen = await browseFolder(folder ?? undefined, 'course');
      if (chosen) setFolder(chosen);
    } catch (cause) {
      setBrowseError(
        cause instanceof Error
          ? cause.message
          : 'The folder window could not open.'
      );
    }
  }
  return (
    <div className="grid gap-1.5">
      <Label>{course.number} is in</Label>
      <div className="flex items-center gap-2">
        <p className="min-w-0 flex-1 rounded-md border bg-muted/40 px-3 py-2 text-sm break-all">
          {storage.data?.folder ?? '…'}
        </p>
        <AlertDialog
          open={open}
          onOpenChange={(next, details) => {
            if (move.isPending) return details.cancel();
            setOpen(next);
            if (next) {
              setFolder(null);
              setBrowseError('');
              move.reset();
            }
          }}
        >
          <AlertDialogTrigger render={<Button variant="outline" />}>
            Move course…
          </AlertDialogTrigger>
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>Move {course.number}</AlertDialogTitle>
              <AlertDialogDescription>
                GraderCraft copies the course to the new folder, checks the
                copy, then removes the old folder. Choose an empty folder, or
                make a new one. You can’t move a course while a scan or other
                job is running.
              </AlertDialogDescription>
            </AlertDialogHeader>
            <div className="grid gap-1.5">
              <Label>New folder</Label>
              <div className="flex items-center gap-2">
                <p className="min-w-0 flex-1 rounded-md border bg-muted/40 px-3 py-2 text-sm break-all">
                  {folder ?? 'Not chosen yet'}
                </p>
                <Button
                  variant="outline"
                  disabled={move.isPending}
                  onClick={() => void browse()}
                >
                  <FolderOpen aria-hidden="true" />
                  Choose…
                </Button>
              </div>
              <FolderNotes problem={check?.problem} warning={check?.warning} />
              {browseError && (
                <p role="alert" className="text-sm text-destructive">
                  {browseError}
                </p>
              )}
            </div>
            {move.isError && (
              <ErrorAlert
                title="The course was not moved."
                error={move.error}
              />
            )}
            <AlertDialogFooter>
              <AlertDialogCancel disabled={move.isPending}>
                Cancel
              </AlertDialogCancel>
              <Button
                disabled={
                  !folder || !check || Boolean(check.problem) || move.isPending
                }
                onClick={() => move.mutate()}
              >
                <SteadyLabel
                  busy={move.isPending}
                  idle="Move course"
                  working={
                    <>
                      <LoaderCircle
                        aria-hidden="true"
                        className="motion-safe:animate-spin"
                      />
                      Moving…
                    </>
                  }
                />
              </Button>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      </div>
    </div>
  );
}
