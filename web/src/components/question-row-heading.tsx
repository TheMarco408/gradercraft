import type { ReactNode } from 'react';
import { ChevronRight } from 'lucide-react';

export const compactQuestionRowClassName =
  'rounded-lg border bg-background px-3 py-2';

export function QuestionRowHeading({
  label,
  prompt,
  handle,
  expanded,
  controls,
  onToggle,
}: {
  label: string;
  prompt?: string;
  handle: ReactNode;
  /** With `onToggle`, the heading opens and closes the question (an
   * accordion: the button sits inside the heading). */
  expanded?: boolean;
  /** The id of what the toggle shows and hides. */
  controls?: string;
  onToggle?: () => void;
}) {
  const preview = prompt !== undefined && (
    <span
      className="min-w-0 truncate text-sm font-normal text-muted-foreground"
      title={prompt}
    >
      {prompt}
    </span>
  );
  if (onToggle)
    return (
      <div className="flex min-w-0 flex-1 items-center gap-2">
        {handle}
        <h3 className="flex min-w-0 flex-1 font-semibold">
          <button
            type="button"
            aria-expanded={expanded}
            aria-controls={controls}
            onClick={onToggle}
            className="flex min-h-9 min-w-0 flex-1 items-center gap-2 rounded-md px-1 text-start focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
          >
            <ChevronRight
              aria-hidden="true"
              className={`size-4 shrink-0 text-muted-foreground motion-safe:transition-transform ${expanded ? 'rotate-90' : ''}`}
            />
            <span className="shrink-0">{label}</span>
            {preview}
          </button>
        </h3>
      </div>
    );
  return (
    <div className="flex min-w-0 flex-1 items-center gap-2">
      {handle}
      <h3 className="shrink-0 font-semibold">{label}</h3>
      {preview}
    </div>
  );
}
