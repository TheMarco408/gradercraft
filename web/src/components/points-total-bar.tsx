import { useState } from 'react';
import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { Pin, Scale, Undo2 } from 'lucide-react';
import {
  balanceDraftPoints,
  type BalancePointsInput,
  type BalancePointsResult,
} from '@/api/course-points';
import type { QAPreview } from '@/api/queries';
import { errorMessage } from '@/lib/error-message';
import { POINT_STEP, isWholeOrHalf } from '@/lib/points';
import {
  balanceRequest,
  questionTotal,
  versionTotal,
} from '@/lib/points-balance';
import { Button } from './ui/button';
import { Checkbox } from './ui/checkbox';
import { Input } from './ui/input';
import { Label } from './ui/label';
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from './ui/sheet';

type Question = QAPreview['document']['questions'][number];
type Mode = BalancePointsInput['mode'];

function format(points: number) {
  return Number.isInteger(points) ? String(points) : points.toFixed(1);
}

/**
 * The running total of one version, and **Balance** to make it add up to a
 * target: keep each question's share or give every question the
 * same, with pinned questions left as they are. The sheet shows the points
 * before and after; Apply hands the result to the editor, which can undo it.
 */
export function PointsTotalBar({
  questions,
  versionLabel,
  usualTotal,
  disabled,
  canUndo,
  onApply,
  onUndo,
}: {
  questions: Question[];
  versionLabel: string;
  usualTotal: number | null | undefined;
  disabled: boolean;
  canUndo: boolean;
  onApply: (result: BalancePointsResult, target: number) => void;
  onUndo: () => void;
}) {
  const total = versionTotal(questions);
  const [open, setOpen] = useState(false);
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 border px-3 py-2 text-sm">
      <p role="status" aria-live="polite">
        {versionLabel ? `Version ${versionLabel} total: ` : 'Total: '}
        <span className="font-medium tabular-nums">{format(total)} points</span>
      </p>
      <div className="flex gap-2">
        {canUndo && (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            data-tone="amber"
            disabled={disabled}
            onClick={onUndo}
          >
            <Undo2 aria-hidden="true" />
            Undo balance
          </Button>
        )}
        <Button
          type="button"
          variant="outline"
          size="sm"
          data-tone="amber"
          disabled={disabled || !questions.length}
          onClick={() => setOpen(true)}
        >
          <Scale aria-hidden="true" />
          Balance points
        </Button>
      </div>
      {open && (
        <BalanceSheet
          questions={questions}
          total={total}
          initialTarget={usualTotal ?? (total > 0 ? total : 100)}
          onClose={() => setOpen(false)}
          onApply={(result, target) => {
            onApply(result, target);
            setOpen(false);
          }}
        />
      )}
    </div>
  );
}

function BalanceSheet({
  questions,
  total,
  initialTarget,
  onClose,
  onApply,
}: {
  questions: Question[];
  total: number;
  initialTarget: number;
  onClose: () => void;
  onApply: (result: BalancePointsResult, target: number) => void;
}) {
  const [targetInput, setTargetInput] = useState(String(initialTarget));
  const [mode, setMode] = useState<Mode>('proportional');
  const [pinned, setPinned] = useState<ReadonlySet<number>>(new Set());
  const target = Number(targetInput);
  const validTarget =
    targetInput.trim() !== '' && target > 0 && isWholeOrHalf(target);
  const body: BalancePointsInput = {
    questions: balanceRequest(questions, pinned),
    target,
    mode,
  };
  const balanced = useQuery({
    queryKey: ['balance-points', body],
    queryFn: ({ signal }) => balanceDraftPoints(body, signal),
    enabled: validTarget,
    retry: false,
    placeholderData: keepPreviousData,
  });
  const result = validTarget && !balanced.isError ? balanced.data : undefined;
  const current = result && !balanced.isPlaceholderData ? result : undefined;

  return (
    <Sheet
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <SheetContent className="gap-0 overflow-y-auto text-sm data-[side=right]:w-full data-[side=right]:sm:max-w-lg">
        <SheetHeader>
          <SheetTitle className="text-base">Balance the points</SheetTitle>
          <SheetDescription className="text-sm">
            The assignment is worth {format(total)} points now. Points are
            rounded to half points and add up to the total exactly. Each
            question’s rubric changes with its points.
          </SheetDescription>
        </SheetHeader>
        <div className="grid gap-5 px-4 pb-4">
          <Label className="grid gap-2 text-sm leading-normal">
            <span>Make the total</span>
            <Input
              type="number"
              inputMode="decimal"
              min={POINT_STEP}
              step={POINT_STEP}
              className="w-32 tabular-nums"
              value={targetInput}
              aria-invalid={!validTarget}
              aria-describedby="balance-target-hint"
              onChange={(event) => setTargetInput(event.target.value)}
            />
            <span
              id="balance-target-hint"
              className="text-xs text-muted-foreground"
            >
              {validTarget
                ? 'Whole or half points, such as 100 or 200.'
                : 'Enter a total above zero in whole or half points.'}
            </span>
          </Label>
          <fieldset className="grid gap-2">
            <legend className="mb-2 text-sm">How to share it</legend>
            {(
              [
                ['proportional', 'Keep each question’s share'],
                ['even', 'Same points for every question'],
              ] as const
            ).map(([value, label]) => (
              <label key={value} className="flex items-center gap-2">
                <input
                  type="radio"
                  name="balance-mode"
                  value={value}
                  checked={mode === value}
                  onChange={() => setMode(value)}
                />
                {label}
              </label>
            ))}
          </fieldset>
          <table className="w-full text-sm">
            <caption className="sr-only">
              Points before and after balancing
            </caption>
            <thead className="text-left text-muted-foreground">
              <tr>
                <th className="py-1 font-normal">Question</th>
                <th className="py-1 font-normal">
                  <span className="inline-flex items-center gap-1">
                    <Pin className="size-3.5" aria-hidden="true" />
                    Keep
                  </span>
                </th>
                <th className="py-1 text-end font-normal">Now</th>
                <th className="py-1 text-end font-normal">After</th>
              </tr>
            </thead>
            <tbody>
              {questions.map((question, index) => {
                const line = question.source_line!;
                const after = current?.questions[index];
                const parts = question.subquestions ?? [];
                return [
                  <tr key={line} className="border-t">
                    <td className="py-1.5">Question {index + 1}</td>
                    <td className="py-1.5">
                      <Checkbox
                        aria-label={`Keep the points of question ${index + 1}`}
                        checked={pinned.has(line)}
                        onCheckedChange={(checked) => {
                          const next = new Set(pinned);
                          if (checked) next.add(line);
                          else next.delete(line);
                          setPinned(next);
                        }}
                      />
                    </td>
                    <td className="py-1.5 text-end tabular-nums">
                      {format(questionTotal(question))}
                    </td>
                    <td className="py-1.5 text-end font-medium tabular-nums">
                      {after ? format(after.points) : '–'}
                    </td>
                  </tr>,
                  ...parts.map((part, partIndex) => (
                    <tr
                      key={part.source_line}
                      className="text-muted-foreground"
                    >
                      <td className="py-0.5 ps-4">
                        Part {String.fromCharCode(97 + partIndex)}
                      </td>
                      <td />
                      <td className="py-0.5 text-end tabular-nums">
                        {format(part.points)}
                      </td>
                      <td className="py-0.5 text-end tabular-nums">
                        {after?.parts[partIndex] !== undefined
                          ? format(after.parts[partIndex])
                          : '–'}
                      </td>
                    </tr>
                  )),
                ];
              })}
            </tbody>
          </table>
          {validTarget && balanced.isError && (
            <p role="alert" className="text-sm text-destructive">
              {errorMessage(balanced.error)}
            </p>
          )}
        </div>
        <SheetFooter className="flex-row justify-end">
          <Button type="button" variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button
            type="button"
            disabled={!current}
            onClick={() => current && onApply(current, target)}
          >
            Apply
          </Button>
        </SheetFooter>
      </SheetContent>
    </Sheet>
  );
}
