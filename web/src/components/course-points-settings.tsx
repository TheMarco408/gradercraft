import { useState, type FormEvent } from 'react';
import type { CoursePoints } from '@/api/course-points';
import { useCoursePoints } from '@/hooks/use-course-points';
import { POINT_STEP, isWholeOrHalf } from '@/lib/points';
import { ErrorAlert } from './error-alert';
import { Button } from './ui/button';
import { Input } from './ui/input';
import { Label } from './ui/label';

/** The course's point defaults: what a new question is worth, how
 * much partial credit takes off, and the total the editor offers. */
export function CoursePointsSettings() {
  const { points, admin, update } = useCoursePoints();
  return (
    <section className="mt-12 grid max-w-xl gap-5 border-t pt-6">
      <div>
        <h2 className="text-base font-semibold">Points</h2>
        <p className="mt-1 text-sm text-muted-foreground">
          New questions start with these points and the Correct, Partially
          Correct and Incorrect rubric. Changing them does not change questions
          you already wrote.
          {!admin && ' Only instructors can change these.'}
        </p>
      </div>
      {points && (
        // Keyed so the form starts again from what was saved.
        <PointsForm
          key={JSON.stringify(points)}
          saved={points}
          disabled={!admin || update.isPending}
          onSave={(patch) => update.mutate(patch)}
        />
      )}
      {update.isError && (
        <ErrorAlert
          title="The points could not be saved."
          error={update.error}
        />
      )}
      <p role="status" className="text-sm text-muted-foreground">
        {update.isSuccess && 'Saved.'}
      </p>
    </section>
  );
}

function PointsForm({
  saved,
  disabled,
  onSave,
}: {
  saved: CoursePoints;
  disabled: boolean;
  onSave: (patch: {
    default_points: number;
    partial_fraction: number;
    target_total: number | null;
  }) => void;
}) {
  const [points, setPoints] = useState(String(saved.default_points));
  const [partial, setPartial] = useState(
    String(Math.round((saved.partial_fraction ?? 0.5) * 100))
  );
  const [total, setTotal] = useState(
    saved.target_total == null ? '' : String(saved.target_total)
  );
  const pointsValue = Number(points);
  const partialValue = Number(partial);
  const totalValue = Number(total);
  const pointsOk =
    points.trim() !== '' && pointsValue > 0 && isWholeOrHalf(pointsValue);
  const partialOk =
    partial.trim() !== '' && partialValue > 0 && partialValue < 100;
  const totalOk =
    total.trim() === '' || (totalValue > 0 && isWholeOrHalf(totalValue));

  function submit(event: FormEvent) {
    event.preventDefault();
    if (!pointsOk || !partialOk || !totalOk) return;
    onSave({
      default_points: pointsValue,
      partial_fraction: partialValue / 100,
      target_total: total.trim() === '' ? null : totalValue,
    });
  }

  return (
    <form className="grid gap-4" onSubmit={submit}>
      <Label className="grid gap-2 text-sm leading-normal">
        <span>Points for a new question</span>
        <Input
          type="number"
          inputMode="decimal"
          min={POINT_STEP}
          step={POINT_STEP}
          className="w-28 tabular-nums"
          value={points}
          disabled={disabled}
          aria-invalid={!pointsOk}
          onChange={(event) => setPoints(event.target.value)}
        />
      </Label>
      <Label className="grid gap-2 text-sm leading-normal">
        <span>Partially correct takes off (% of the points)</span>
        <Input
          type="number"
          inputMode="numeric"
          min="1"
          max="99"
          step="1"
          className="w-28 tabular-nums"
          value={partial}
          disabled={disabled}
          aria-invalid={!partialOk}
          onChange={(event) => setPartial(event.target.value)}
        />
      </Label>
      <Label className="grid gap-2 text-sm leading-normal">
        <span>Usual total for an assignment (optional)</span>
        <Input
          type="number"
          inputMode="decimal"
          min={POINT_STEP}
          step={POINT_STEP}
          placeholder="For example 100"
          className="w-28 tabular-nums"
          value={total}
          disabled={disabled}
          aria-invalid={!totalOk}
          onChange={(event) => setTotal(event.target.value)}
        />
        <span className="text-xs text-muted-foreground">
          Balance points in the editor starts from this total.
        </span>
      </Label>
      {(!pointsOk || !partialOk || !totalOk) && (
        <p role="alert" className="text-sm text-destructive">
          {!pointsOk
            ? 'Points must be more than zero, in whole or half points.'
            : !partialOk
              ? 'Partial credit must take off between 1% and 99%.'
              : 'The total must be more than zero, in whole or half points.'}
        </p>
      )}
      <div>
        <Button
          type="submit"
          disabled={disabled || !pointsOk || !partialOk || !totalOk}
        >
          Save points
        </Button>
      </div>
    </form>
  );
}
