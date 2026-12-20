/**
 * Course settings → Grading: where the Grade page opens. The choice belongs
 * to this browser, like the grading shortcuts, so each grader has their own.
 */
import { useId } from 'react';
import { setPreference, usePreferences } from '@/stores/preferences';

const choices = [
  {
    value: 'first',
    label: 'Question 1',
    hint: 'Always the first question of the first submission.',
  },
  {
    value: 'ungraded',
    label: 'The first ungraded answer',
    hint: 'Go on where you stopped: the earliest question that still needs a grade.',
  },
] as const;

/** The two choices, saved as soon as one is picked. */
export function GradingStartSettings() {
  const id = useId();
  const start = usePreferences((state) => state.gradingStart);
  return (
    <section className="mt-12 grid max-w-xl gap-4 border-t pt-6">
      <div>
        <h2 className="text-base font-semibold">Grading</h2>
        <p className="mt-1 text-sm text-muted-foreground">
          This applies to every course in this browser.
        </p>
      </div>
      <fieldset className="grid gap-2">
        <legend className="mb-1 text-sm font-medium">Start grading at</legend>
        {choices.map(({ value, label, hint }) => (
          <label key={value} className="flex items-start gap-2 text-sm">
            <input
              type="radio"
              name={id}
              value={value}
              className="mt-0.5 size-4 accent-primary"
              checked={start === value}
              onChange={() => setPreference('gradingStart', value)}
            />
            <span>
              {label}
              <span className="block text-muted-foreground">{hint}</span>
            </span>
          </label>
        ))}
      </fieldset>
    </section>
  );
}
