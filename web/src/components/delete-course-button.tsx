import { useId, useState } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import type { CopyJob } from '@/api/course-copies';
import { freedSpaceQuery } from '@/api/next-term';
import { deleteCourse } from '@/api/workspace';
import { SaveCourseCopyForm } from '@/components/course-copy';
import { ErrorAlert } from '@/components/error-alert';
import { SteadyLabel } from '@/components/steady-label';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { formatSize } from '@/lib/format-size';

/** "Frees 47.5 MB.": what deleting removes; nothing shown until it is known. */
function Frees({ courseId }: { courseId: string }) {
  const space = useQuery(freedSpaceQuery(courseId));
  return space.data ? ` Frees ${formatSize(space.data.bytes)}.` : null;
}

export function DeleteCourseButton({
  course,
  onDeleted,
  size,
  className,
  archive = false,
}: {
  course: { id: string; number: string };
  onDeleted: () => unknown;
  size?: 'sm';
  className?: string;
  /** Course settings → Archive course…: starts at "Save a course copy first". */
  archive?: boolean;
}) {
  // One button per course card: each dialog's form needs its own ids.
  const formId = useId();
  const inputId = useId();
  const copyFormId = useId();
  // Offer a course copy first; deleting without one cannot be undone.
  const first = archive ? 'copy' : 'offer';
  const [step, setStep] = useState<'offer' | 'copy' | 'confirm'>(first);
  const [copy, setCopy] = useState<CopyJob>();
  const [typed, setTyped] = useState('');
  const remove = useMutation({
    mutationFn: () => deleteCourse(course.id, typed),
    onSuccess: onDeleted,
  });
  const confirmed = typed.trim() === course.number;
  return (
    <AlertDialog
      onOpenChange={(open, details) => {
        if (remove.isPending) return details.cancel();
        if (open) {
          remove.reset();
          setTyped('');
          setStep(first);
          setCopy(undefined);
        }
      }}
    >
      <AlertDialogTrigger
        render={
          <Button
            variant={archive ? 'outline' : 'destructive'}
            size={size}
            className={className}
          />
        }
      >
        {archive ? 'Archive course…' : 'Delete course'}
      </AlertDialogTrigger>
      {/* Three buttons on the first step: wider than the default box. */}
      <AlertDialogContent className="data-[size=default]:sm:max-w-lg">
        {step === 'offer' && (
          <>
            <AlertDialogHeader>
              <AlertDialogTitle className="wrap-anywhere">
                Delete {course.number}?
              </AlertDialogTitle>
              <AlertDialogDescription>
                Deleting cannot be undone. Save a course copy first to keep
                every assignment, grade and comment in one file you can open
                again later.
                <Frees courseId={course.id} />
              </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter className="flex-wrap">
              <AlertDialogCancel>Cancel</AlertDialogCancel>
              <Button variant="warning" onClick={() => setStep('confirm')}>
                Delete without a copy
              </Button>
              <Button autoFocus onClick={() => setStep('copy')}>
                Save a course copy first
              </Button>
            </AlertDialogFooter>
          </>
        )}
        {step === 'copy' && (
          <>
            <AlertDialogHeader>
              <AlertDialogTitle className="wrap-anywhere">
                {archive
                  ? `Archive ${course.number}: save a copy`
                  : `Save a copy of ${course.number}`}
              </AlertDialogTitle>
              <AlertDialogDescription
                className={archive ? undefined : 'sr-only'}
              >
                {archive
                  ? 'Archiving saves the course as one file, then deletes the course from this computer.'
                  : 'Save the course as one file before deleting it.'}
                {archive && <Frees courseId={course.id} />}
              </AlertDialogDescription>
            </AlertDialogHeader>
            <SaveCourseCopyForm
              course={course}
              formId={copyFormId}
              onReady={setCopy}
            />
            <AlertDialogFooter className="flex-wrap">
              <AlertDialogCancel>Cancel</AlertDialogCancel>
              {copy ? (
                <Button
                  variant="destructive"
                  onClick={() => setStep('confirm')}
                >
                  Continue to delete
                </Button>
              ) : (
                <Button type="submit" form={copyFormId}>
                  Save course copy
                </Button>
              )}
            </AlertDialogFooter>
          </>
        )}
        {step === 'confirm' && (
          <>
            <AlertDialogHeader>
              <AlertDialogTitle className="wrap-anywhere">
                {archive ? 'Archive' : 'Delete'} {course.number}?
              </AlertDialogTitle>
              <AlertDialogDescription>
                This permanently deletes its assignments, scans, submissions,
                grades, and roster. Any running processing stops after its
                current step.{' '}
                {copy
                  ? `Check that ${copy.filename} finished downloading first.`
                  : 'This cannot be undone.'}
                <Frees courseId={course.id} />
              </AlertDialogDescription>
            </AlertDialogHeader>
            <form
              id={formId}
              className="grid gap-1.5"
              onSubmit={(event) => {
                event.preventDefault();
                if (confirmed) remove.mutate();
              }}
            >
              <Label htmlFor={inputId}>Type {course.number} to confirm</Label>
              <Input
                id={inputId}
                value={typed}
                autoComplete="off"
                autoFocus
                disabled={remove.isPending}
                onChange={(event) => setTyped(event.target.value)}
              />
            </form>
            {remove.isError && <ErrorAlert error={remove.error} />}
            <AlertDialogFooter className="flex-wrap">
              <AlertDialogCancel disabled={remove.isPending}>
                Cancel
              </AlertDialogCancel>
              <AlertDialogAction
                type="submit"
                form={formId}
                variant="danger"
                disabled={!confirmed || remove.isPending}
              >
                <SteadyLabel
                  busy={remove.isPending}
                  idle="Delete course"
                  working="Deleting…"
                />
              </AlertDialogAction>
            </AlertDialogFooter>
          </>
        )}
      </AlertDialogContent>
    </AlertDialog>
  );
}
