import { useId, useRef, useState, type FormEvent } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { LoaderCircle } from 'lucide-react';
import { nextTerm, startNextTerm } from '@/api/next-term';
import { assignmentsQuery } from '@/api/queries';
import type { Course } from '@/api/workspace';
import { CourseFields } from '@/components/course-fields';
import {
  CourseFolderField,
  useFolderCheck,
} from '@/components/course-folder-field';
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
import { Checkbox } from '@/components/ui/checkbox';
import { FieldError } from '@/components/ui/field';
import { Label } from '@/components/ui/label';
import {
  courseDraftErrors,
  type CourseDraft,
  type CourseDraftErrors,
} from '@/lib/course-draft';

function draftFor(
  course: Pick<Course, 'number' | 'name' | 'term' | 'year'>
): CourseDraft {
  return {
    number: course.number,
    name: course.name ?? '',
    ...nextTerm(course),
  };
}

/**
 * Course settings → Start next term…: a new course with this one's answer
 * keys, pictures, styles and settings, and none of its students or grades.
 */
export function StartNextTermButton({
  course,
}: {
  course: { id: string } & Pick<Course, 'number' | 'name' | 'term' | 'year'>;
}) {
  const assignments = useQuery(assignmentsQuery);
  const [draft, setDraft] = useState(() => draftFor(course));
  const [folder, setFolder] = useState<string | null>(null);
  const folderCheck = useFolderCheck(folder);
  const [errors, setErrors] = useState<CourseDraftErrors>({});
  // Ids left unticked: every assignment is ticked until the teacher unticks it.
  const [unticked, setUnticked] = useState<ReadonlySet<string>>(new Set());
  const numberInput = useRef<HTMLInputElement>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const listId = useId();
  const list = assignments.data ?? [];
  const create = useMutation({
    mutationFn: () =>
      startNextTerm(course.id, {
        ...draft,
        number: draft.number.trim(),
        name: draft.name.trim(),
        ...(folder && { folder }),
        assignment_ids: list
          .filter((item) => !unticked.has(item.id))
          .map((item) => item.id),
      }),
    onSuccess: (created) => window.location.assign(created.url),
    onError: () => numberInput.current?.focus(),
  });
  function toggle(id: string, checked: boolean) {
    const next = new Set(unticked);
    if (checked) next.delete(id);
    else next.add(id);
    setUnticked(next);
  }
  function submit(event: FormEvent) {
    event.preventDefault();
    if (create.isPending || folderCheck?.problem) return;
    const next = courseDraftErrors(draft);
    setErrors(next);
    if (next.number) return numberInput.current?.focus();
    if (next.name) return nameInput.current?.focus();
    create.mutate();
  }
  return (
    <AlertDialog
      onOpenChange={(open, details) => {
        if (create.isPending) return details.cancel();
        if (open) {
          setDraft(draftFor(course));
          setFolder(null);
          setErrors({});
          setUnticked(new Set());
          create.reset();
        }
      }}
    >
      <AlertDialogTrigger render={<Button variant="outline" />}>
        Start next term…
      </AlertDialogTrigger>
      <AlertDialogContent initialFocus={numberInput}>
        <form noValidate onSubmit={submit} className="grid gap-4">
          <AlertDialogHeader>
            <AlertDialogTitle>Start next term</AlertDialogTitle>
            <AlertDialogDescription>
              Makes a new course with the answer keys, rubrics, pictures,
              assignment styles, points and checks you tick below. Students,
              scans, submissions and grades stay with {course.number}.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <CourseFields
            idPrefix="next-term"
            draft={draft}
            onChange={(next) => {
              setDraft(next);
              setErrors({});
              if (create.isError) create.reset();
            }}
            errors={errors}
            readOnly={create.isPending}
            numberInput={numberInput}
            nameInput={nameInput}
          />
          <CourseFolderField
            draft={draft}
            folder={folder}
            onFolder={setFolder}
            readOnly={create.isPending}
          />
          <fieldset className="grid gap-2" aria-describedby={listId}>
            <legend className="text-sm font-medium">Assignments to copy</legend>
            {assignments.isPending && (
              <p className="text-sm text-muted-foreground">Loading…</p>
            )}
            {assignments.isError && (
              <p role="alert" className="text-sm text-destructive">
                The assignments could not be loaded.
              </p>
            )}
            {assignments.data?.length === 0 && (
              <p id={listId} className="text-sm text-muted-foreground">
                This course has no assignments yet. The new course gets its
                styles and settings only.
              </p>
            )}
            <ul className="grid max-h-48 gap-2 overflow-y-auto">
              {list.map((item) => (
                <li key={item.id}>
                  <Label className="flex items-center gap-2 text-sm leading-normal font-normal">
                    <Checkbox
                      checked={!unticked.has(item.id)}
                      disabled={create.isPending}
                      onCheckedChange={(checked) =>
                        toggle(item.id, Boolean(checked))
                      }
                    />
                    <span className="wrap-anywhere">{item.title}</span>
                  </Label>
                </li>
              ))}
            </ul>
          </fieldset>
          <FieldError>{create.error?.message}</FieldError>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={create.isPending}>
              Cancel
            </AlertDialogCancel>
            <Button
              type="submit"
              disabled={
                create.isPending ||
                assignments.isPending ||
                Boolean(folderCheck?.problem)
              }
            >
              <SteadyLabel
                busy={create.isPending}
                idle="Start next term"
                working={
                  <>
                    <LoaderCircle
                      aria-hidden="true"
                      className="motion-safe:animate-spin"
                    />
                    Making the course…
                  </>
                }
              />
            </Button>
          </AlertDialogFooter>
        </form>
      </AlertDialogContent>
    </AlertDialog>
  );
}
