import { useId } from 'react';
import { Link } from '@tanstack/react-router';
import { useQuery } from '@tanstack/react-query';
import { CircleAlert } from 'lucide-react';
import { outlineQuery } from '@/api/outline';
import { useCourseChecks } from '@/hooks/use-course-checks';
import { Checkbox } from './ui/checkbox';
import { Label } from './ui/label';

const listFormat = new Intl.ListFormat('en', { type: 'conjunction' });

/** Non-blocking: answers are cut from areas nobody has confirmed yet. */
export function UncheckedAreasWarning({
  assignmentId,
}: {
  assignmentId: string;
}) {
  const outline = useQuery(outlineQuery(assignmentId)).data;
  const unchecked = outline?.unchecked_versions ?? [];
  if (!outline || unchecked.length === 0) return null;
  const which =
    outline.versions.length > 1
      ? listFormat.format(unchecked.map((version) => `Version ${version}`))
      : 'this assignment';
  return (
    <p
      role="status"
      className="flex flex-wrap items-center gap-x-1 border border-chart-4/40 bg-chart-4/10 p-3 text-sm"
    >
      <CircleAlert
        className="size-4 shrink-0 text-chart-4"
        aria-hidden="true"
      />
      The answer areas for {which} haven't been checked yet. Answers will be cut
      from them as they are.
      <Link
        to="/assignments/$assignmentId/outline"
        params={{ assignmentId }}
        search={{ version: unchecked[0] }}
        className="underline underline-offset-4"
      >
        Open the outline
      </Link>
    </p>
  );
}

/** Instructors can skip the split check whenever nothing is flagged. */
export function SkipSplitCheck({ disabled }: { disabled: boolean }) {
  const { checks, admin, update } = useCourseChecks();
  const id = useId();
  if (!admin || !checks) return null;
  return (
    <div className="flex basis-full items-center gap-2">
      <Checkbox
        id={id}
        checked={checks.check_splits === 'skip_when_clean'}
        disabled={disabled || update.isPending}
        onCheckedChange={(checked) =>
          update.mutate({
            check_splits: checked ? 'skip_when_clean' : 'always',
          })
        }
      />
      <Label htmlFor={id} className="text-sm">
        Skip this check next time when nothing is flagged
      </Label>
    </div>
  );
}
