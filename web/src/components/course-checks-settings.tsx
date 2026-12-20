import { useId } from 'react';
import type { CourseChecks } from '@/api/course-checks';
import { useCourseChecks } from '@/hooks/use-course-checks';
import { ErrorAlert } from './error-alert';

type Option<T extends string> = { value: T; label: string };

const ANSWER_AREAS: Option<CourseChecks['answer_areas']>[] = [
  { value: 'ask', label: 'Ask each time' },
  { value: 'find', label: 'Find them automatically' },
  { value: 'draw', label: 'Draw them myself' },
];
const CHECK_AREAS: Option<CourseChecks['check_answer_areas']>[] = [
  { value: 'ask', label: 'Ask each time' },
  { value: 'always', label: 'Always check' },
  { value: 'skip_when_clean', label: 'Skip when nothing is flagged' },
];
const CHECK_SPLITS: Option<CourseChecks['check_splits']>[] = [
  { value: 'always', label: 'Always check' },
  { value: 'skip_when_clean', label: 'Skip when nothing is flagged' },
];

function Choice<T extends string>({
  legend,
  description,
  options,
  value,
  disabled,
  onChange,
}: {
  legend: string;
  description: string;
  options: Option<T>[];
  value: T | undefined;
  disabled: boolean;
  onChange: (value: T) => void;
}) {
  const name = useId();
  return (
    <fieldset className="grid gap-1.5" disabled={disabled}>
      <legend className="text-sm font-medium">{legend}</legend>
      <p className="text-sm text-muted-foreground">{description}</p>
      {options.map((option) => (
        <label key={option.value} className="flex items-center gap-2 text-sm">
          <input
            type="radio"
            name={name}
            className="size-4 accent-primary"
            value={option.value}
            checked={value === option.value}
            disabled={disabled}
            onChange={() => onChange(option.value)}
          />
          {option.label}
        </label>
      ))}
    </fieldset>
  );
}

/** The course's remembered choices about finding and checking answer areas and splits. */
export function CourseChecksSettings() {
  const { checks, admin, update } = useCourseChecks();
  const disabled = !admin || update.isPending;
  return (
    <section className="mt-12 grid max-w-xl gap-5 border-t pt-6">
      <div>
        <h2 className="text-base font-semibold">Checks</h2>
        <p className="mt-1 text-sm text-muted-foreground">
          GraderCraft always stops for a check when it flags something, whatever
          you choose here.
          {!admin && ' Only instructors can change these.'}
        </p>
      </div>
      <Choice
        legend="Answer areas on a new template"
        description="What happens after you upload your own blank assignment."
        options={ANSWER_AREAS}
        value={checks?.answer_areas}
        disabled={disabled}
        onChange={(answer_areas) => update.mutate({ answer_areas })}
      />
      <Choice
        legend="Checking found answer areas"
        description="Whether you look over the boxes GraderCraft found before they are used."
        options={CHECK_AREAS}
        value={checks?.check_answer_areas}
        disabled={disabled}
        onChange={(check_answer_areas) => update.mutate({ check_answer_areas })}
      />
      <Choice
        legend="Checking scan splits"
        description="Whether you look over how a scan was split into submissions."
        options={CHECK_SPLITS}
        value={checks?.check_splits}
        disabled={disabled}
        onChange={(check_splits) => update.mutate({ check_splits })}
      />
      {update.isError && (
        <ErrorAlert
          title="The checks could not be saved."
          error={update.error}
        />
      )}
      <p role="status" className="text-sm text-muted-foreground">
        {update.isSuccess && 'Saved.'}
      </p>
    </section>
  );
}
