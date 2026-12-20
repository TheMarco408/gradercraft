import { useId, useState } from 'react';
import type { QuestionEdit } from '@/api/queries';
import {
  MAX_SPACE_LINES,
  clampLines,
  type SpaceSetting,
} from '@/lib/answer-space';
import { useLayoutLock } from '@/lib/layout-lock';
import { Input } from './ui/input';

type Kind = 'question' | 'part' | 'parent';

/**
 * A question's answer space: shared with the other questions on
 * its page, a number of ruled lines, or the rest of the page; and whether it
 * starts on a new page. A part takes lines only; a question with parts only
 * chooses its page, since its parts have the space.
 */
export function AnswerSpaceField({
  kind,
  space,
  newPage,
  disabled,
  onChange,
}: {
  kind: Kind;
  space: SpaceSetting | null | undefined;
  newPage: boolean;
  disabled: boolean;
  onChange: (change: Pick<QuestionEdit, 'space' | 'new_page'>) => void;
}) {
  const id = useId();
  const locked = useLayoutLock();
  const setting = space ?? 'auto';
  const [lines, setLines] = useState(
    typeof setting === 'number' ? String(setting) : '6'
  );
  const mode = typeof setting === 'number' ? 'lines' : setting;
  const options: [string, string][] = [
    ['auto', 'Share the space left'],
    ['lines', 'Lines'],
    ...(kind === 'question'
      ? [['rest', 'Rest of the page'] as [string, string]]
      : []),
  ];
  return (
    <fieldset className="space-y-2" disabled={disabled || !!locked}>
      <legend className="mb-2 font-medium" data-kind="space">
        Answer space
      </legend>
      {locked && <p className="text-sm text-muted-foreground">{locked}</p>}
      {kind !== 'parent' && (
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-sm">
          {options.map(([value, label]) => (
            <label key={value} className="flex items-center gap-1.5">
              <input
                type="radio"
                name={`${id}-space`}
                value={value}
                checked={mode === value}
                onChange={() =>
                  onChange({
                    space:
                      value === 'lines'
                        ? clampLines(Number(lines) || 6)
                        : (value as 'auto' | 'rest'),
                  })
                }
              />
              {label}
              {value === 'lines' && (
                <Input
                  type="number"
                  min="1"
                  max={MAX_SPACE_LINES}
                  step="1"
                  aria-label="Number of lines"
                  className="h-8 w-16 tabular-nums"
                  value={lines}
                  onFocus={() => {
                    if (mode !== 'lines')
                      onChange({ space: clampLines(Number(lines) || 6) });
                  }}
                  onChange={(event) => {
                    setLines(event.target.value);
                    const value = Number(event.target.value);
                    if (
                      Number.isInteger(value) &&
                      value >= 1 &&
                      value <= MAX_SPACE_LINES
                    )
                      onChange({ space: value });
                  }}
                  onBlur={() => {
                    if (typeof setting === 'number') setLines(String(setting));
                  }}
                />
              )}
            </label>
          ))}
        </div>
      )}
      {kind !== 'part' && (
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={newPage}
            disabled={disabled || !!locked}
            onChange={(event) => onChange({ new_page: event.target.checked })}
          />
          Start on a new page
        </label>
      )}
    </fieldset>
  );
}
