import { useRef, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { addStandardRubrics } from '@/api/answer-key-save';
import { useCoursePoints } from '@/hooks/use-course-points';
import type { KeyRow } from '@/lib/answer-key-rows';
import { errorMessage } from '@/lib/error-message';
import {
  DEFAULT_POINTS,
  standardRubricFills,
  type RubricFill,
} from '@/lib/standard-rubric';
import { ErrorAlert } from './error-alert';
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from './ui/alert-dialog';
import { Button } from './ui/button';

const signed = (value: number) => `${value < 0 ? '-' : '+'}${Math.abs(value)}`;

/** What each question will get: its number and the three items with points. */
export function StandardRubricPreview({ fills }: { fills: RubricFill[] }) {
  return (
    <ul
      aria-label="Rubrics to add"
      className="max-h-72 divide-y overflow-y-auto border text-sm"
    >
      {fills.map(({ row, rubric }) => (
        <li key={row.key} className="grid gap-0.5 p-2">
          <span className="font-medium">
            {row.number}
            {row.version && (
              <span className="font-normal"> · version {row.version}</span>
            )}
            <span className="font-normal text-muted-foreground">
              {' '}
              · {row.points} {row.points === 1 ? 'point' : 'points'}
            </span>
          </span>
          <span className="text-muted-foreground">
            {rubric
              .map(
                (item) => `${item.label} (${signed(item.points_delta ?? 0)})`
              )
              .join(' · ')}
          </span>
        </li>
      ))}
    </ul>
  );
}

/**
 * "Add standard rubrics": shown while any question or part has no
 * rubric. It lists what will be added, then saves them all in one step; the
 * page's Undo notice takes exactly that back. Questions with a rubric are
 * never touched.
 */
export function AddStandardRubricsButton({
  assignmentId,
  rows,
}: {
  assignmentId: string;
  rows: KeyRow[];
}) {
  const client = useQueryClient();
  const points = useCoursePoints().points ?? DEFAULT_POINTS;
  const fills = standardRubricFills(rows, points.partial_fraction);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const pending = useRef(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  if (!fills.length && !open) return null;

  async function add() {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError('');
    try {
      await addStandardRubrics(
        client,
        assignmentId,
        fills.map(({ row }) => ({
          questionId: row.questionId,
          version: row.version,
        })),
        points.partial_fraction
      );
      setOpen(false);
    } catch (cause) {
      setError(errorMessage(cause, 'Could not add the standard rubrics.'));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }

  return (
    <>
      <Button
        ref={triggerRef}
        variant="outline"
        data-tone="blue"
        onClick={() => {
          setError('');
          setOpen(true);
        }}
      >
        Add standard rubrics
      </Button>
      <AlertDialog
        open={open}
        onOpenChange={(next) => {
          if (!pending.current) setOpen(next);
        }}
      >
        <AlertDialogContent finalFocus={triggerRef}>
          <AlertDialogHeader>
            <AlertDialogTitle>Add standard rubrics</AlertDialogTitle>
            <AlertDialogDescription>
              {fills.length}{' '}
              {fills.length === 1 ? 'question has' : 'questions have'} no
              rubric. Each gets Correct, Partially Correct (
              {Math.round(points.partial_fraction * 100)}% off) and Incorrect
              from Course settings → Points, scaled to its points. Questions
              that already have a rubric are not changed, and Undo takes these
              back.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <StandardRubricPreview fills={fills} />
          {error && <ErrorAlert error={error} />}
          <AlertDialogFooter>
            <AlertDialogCancel disabled={busy}>Cancel</AlertDialogCancel>
            <Button
              type="button"
              disabled={busy || !fills.length}
              onClick={() => void add()}
            >
              {busy ? 'Adding…' : 'Add rubrics'}
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
