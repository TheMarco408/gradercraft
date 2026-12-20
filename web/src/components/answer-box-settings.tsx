import { cn } from 'cn';
import type { AnswerBoxes } from '@/api/assignment-styles';
import {
  LABEL_OPTIONS,
  SPACE_OPTIONS,
  questionLabel,
} from '@/lib/answer-box-options';
import { Label } from './ui/label';
import { Switch } from './ui/switch';

/** Label, writing space and border for every question box of a style. */
export function AnswerBoxSettings({
  value,
  disabled = false,
  onChange,
}: {
  value: AnswerBoxes;
  disabled?: boolean;
  onChange: (next: AnswerBoxes) => void;
}) {
  return (
    <div className="grid gap-6 md:grid-cols-[minmax(0,1fr)_minmax(0,20rem)]">
      <div className="grid content-start gap-5">
        <fieldset className="grid gap-2" disabled={disabled}>
          <legend className="mb-1 text-sm font-medium">Question labels</legend>
          {LABEL_OPTIONS.map((option) => (
            <label
              key={option.value}
              className="flex items-center gap-2 text-sm"
            >
              <input
                type="radio"
                name="answer-label"
                value={option.value}
                checked={value.label === option.value}
                onChange={() => onChange({ ...value, label: option.value })}
              />
              <span className="font-mono text-[13px]">{option.label}</span>
            </label>
          ))}
        </fieldset>
        <fieldset className="grid gap-2" disabled={disabled}>
          <legend className="mb-1 text-sm font-medium">Writing space</legend>
          {SPACE_OPTIONS.map((option) => (
            <label
              key={option.value}
              className="flex items-center gap-2 text-sm"
            >
              <input
                type="radio"
                name="answer-space"
                value={option.value}
                checked={value.space === option.value}
                onChange={() => onChange({ ...value, space: option.value })}
              />
              {option.label}
              <span className="text-muted-foreground">{option.hint}</span>
            </label>
          ))}
        </fieldset>
        <div className="flex items-center gap-3">
          <Switch
            id="answer-border"
            checked={value.border}
            disabled={disabled}
            onCheckedChange={(border) => onChange({ ...value, border })}
          />
          <Label htmlFor="answer-border" className="text-sm">
            Border around each question
          </Label>
        </div>
        <p className="text-sm text-muted-foreground">
          Lines and squares print in light gray, so they are never mistaken for
          writing. Where each answer box sits does not change.
        </p>
      </div>
      <AnswerBoxPreview boxes={value} />
    </div>
  );
}

const PAPER_LINES =
  'repeating-linear-gradient(to bottom, transparent 0, transparent 21px, #cccccc 21px, #cccccc 22px)';
const PAPER_GRID =
  'linear-gradient(to right, #d6d6d6 1px, transparent 1px), linear-gradient(to bottom, #d6d6d6 1px, transparent 1px)';

/** A sketch of one question box as it prints. */
export function AnswerBoxPreview({ boxes }: { boxes: AnswerBoxes }) {
  return (
    <figure className="grid content-start gap-2">
      <div
        aria-hidden="true"
        className={cn(
          'bg-white p-3 font-serif text-[13px] text-neutral-800 shadow-sm',
          boxes.border
            ? 'border border-black'
            : 'border border-dashed border-neutral-300'
        )}
      >
        <p>
          <span className="font-bold">{questionLabel(1, 10, boxes.label)}</span>{' '}
          Explain how a hash table handles collisions.
        </p>
        <div
          className="mt-2 h-28"
          style={
            boxes.space === 'lined'
              ? { backgroundImage: PAPER_LINES }
              : boxes.space === 'grid'
                ? { backgroundImage: PAPER_GRID, backgroundSize: '14px 14px' }
                : undefined
          }
        />
      </div>
      <figcaption className="text-xs text-muted-foreground">
        Preview of one question{boxes.border ? '' : ' (dashed edge: no border)'}
      </figcaption>
    </figure>
  );
}
