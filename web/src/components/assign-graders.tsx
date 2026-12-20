import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { authQuery } from '@/api/auth';
import { answerFieldsQuery } from '@/api/queries';
import {
  questionAssignmentsQuery,
  saveQuestionAssignments,
} from '@/api/question-assignments';
import { ErrorAlert } from './error-alert';
import { Button } from './ui/button';
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from './ui/sheet';

const UNASSIGNED = '';

/** Whether this person assigns graders: an instructor, with sign-in on. */
function useCanAssignGraders() {
  const auth = useQuery(authQuery).data;
  return Boolean(auth?.enabled && auth.role === 'instructor');
}

function Panel({
  assignmentId,
  onClose,
}: {
  assignmentId: string;
  onClose: () => void;
}) {
  const client = useQueryClient();
  const { data: current } = useQuery(questionAssignmentsQuery(assignmentId));
  const { data: fields } = useQuery(answerFieldsQuery(assignmentId));
  const [edits, setEdits] = useState<Record<string, string>>({});
  const questions = [
    ...new Map((fields ?? []).map((field) => [field.question_id, field])),
  ].map(([, field]) => field);
  const chosen = (id: string) => edits[id] ?? current?.assignments[id] ?? '';
  const save = useMutation({
    mutationFn: () => {
      const next: Record<string, string> = {};
      for (const { question_id } of questions) {
        const grader = chosen(question_id);
        if (grader !== UNASSIGNED) next[question_id] = grader;
      }
      return saveQuestionAssignments(assignmentId, next);
    },
    onSuccess: async (saved) => {
      client.setQueryData(
        questionAssignmentsQuery(assignmentId).queryKey,
        saved
      );
      setEdits({});
      onClose();
    },
  });
  return (
    <>
      <div className="grid gap-3 overflow-y-auto px-4 text-sm">
        {current && current.people.length === 0 && (
          <p className="text-muted-foreground">
            Add graders on the People page first.
          </p>
        )}
        {questions.map((field) => (
          <label
            key={field.question_id}
            className="grid gap-1 sm:grid-cols-[1fr_14rem] sm:items-center sm:gap-3"
          >
            <span className="min-w-0 truncate" title={field.prompt}>
              Question {field.label}
              <span className="text-muted-foreground">
                {' '}
                · {field.points} pts
              </span>
            </span>
            <select
              className="h-9 rounded-md border bg-background px-2"
              value={chosen(field.question_id)}
              onChange={(event) =>
                setEdits({ ...edits, [field.question_id]: event.target.value })
              }
            >
              <option value={UNASSIGNED}>Unassigned</option>
              {(current?.people ?? []).map((person) => (
                <option key={person} value={person}>
                  {person}
                </option>
              ))}
            </select>
          </label>
        ))}
        {save.isError && (
          <ErrorAlert
            title="The assignments could not be saved."
            error={save.error}
          />
        )}
      </div>
      <SheetFooter className="flex-row justify-end">
        <Button variant="outline" onClick={onClose}>
          Cancel
        </Button>
        <Button
          disabled={save.isPending || !current}
          onClick={() => save.mutate()}
        >
          Save
        </Button>
      </SheetFooter>
    </>
  );
}

/** Instructors divide grading: each question goes to one grader, or stays
 * unassigned. Anyone may still grade any question, after a confirmation. */
export function AssignGraders({ assignmentId }: { assignmentId: string }) {
  const [open, setOpen] = useState(false);
  const allowed = useCanAssignGraders();
  if (!allowed) return null;
  return (
    <>
      <Button variant="outline" onClick={() => setOpen(true)}>
        Assign graders
      </Button>
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetContent className="gap-3 text-sm data-[side=right]:w-full data-[side=right]:sm:max-w-xl">
          <SheetHeader>
            <SheetTitle className="text-base">Assign graders</SheetTitle>
            <SheetDescription className="text-sm">
              Each question goes to one grader. Someone else can still grade it
              after confirming.
            </SheetDescription>
          </SheetHeader>
          {open && (
            <Panel assignmentId={assignmentId} onClose={() => setOpen(false)} />
          )}
        </SheetContent>
      </Sheet>
    </>
  );
}
