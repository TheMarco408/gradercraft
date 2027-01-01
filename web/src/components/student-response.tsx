/**
 * The student response on the Grade page: one frame whose toolbar switches
 * between the answer's cut picture and the full paper it comes from.
 *
 * The frame and the switch are always the same elements, whatever is shown.
 * So the keyboard focus stays on the switch when it is used, and it is there
 * for a question without a picture too. Each view puts its own controls in
 * the toolbar through a portal: React draws them inside another element.
 */
import { lazy, Suspense, useState, type ReactNode } from 'react';
import { cn } from 'cn';
import { workspaceUrl } from '@/api/client';
import type { Answer } from '@/api/queries';
import {
  useGradingHotkeys,
  useGradingShortcutHints,
} from '@/hooks/use-grading-hotkeys';
import { readingLabel } from '@/lib/reading-label';
import {
  setPreference,
  switchGradingView,
  usePreferences,
} from '@/stores/preferences';
import { AnswerCrop } from './answer-crop';
import { GradingText } from './grading-text';
import { PaneLoading } from './loading';
import { Button } from './ui/button';

// The page viewer brings the PDF reader with it, which is large, so it is
// loaded when the full paper is first chosen and not with the Grade page.
const FullPaper = lazy(async () => ({
  default: (await import('./full-paper')).FullPaper,
}));

/** Says where a reading came from: a rough one, the assistant's, or a circled choice. */
function ReadingLabel({ answer }: { answer: Answer }) {
  const label = readingLabel(answer.response_source, answer.response_provider);
  return label && <span className="font-normal"> ({label})</span>;
}

/** The two-way switch. Plain buttons rather than tabs: the arrow keys must
 * keep changing the student while one of them has the focus. */
function ViewSwitch() {
  const view = usePreferences((state) => state.gradingView);
  const { shortcut, shortcutAria } = useGradingShortcutHints();
  const key = shortcut('switchView');
  return (
    <div
      role="group"
      aria-label="Show the answer or the full paper"
      className="flex shrink-0 border border-border"
    >
      {(
        [
          { value: 'answer', label: 'Answer' },
          { value: 'paper', label: 'Full paper' },
        ] as const
      ).map(({ value, label }) => (
        <Button
          key={value}
          type="button"
          size="sm"
          variant={view === value ? 'secondary' : 'ghost'}
          aria-pressed={view === value}
          aria-keyshortcuts={shortcutAria('switchView')}
          title={key ? `${label} (${key} switches)` : label}
          onClick={() => setPreference('gradingView', value)}
        >
          {label}
        </Button>
      ))}
    </div>
  );
}

/** Give it a `key` of the paper, so nothing of one paper is kept for the
 * next. With `fill` (wide screens only) it takes the height its parent leaves. */
export function StudentResponse({
  assignmentId,
  submissionId,
  questionId,
  answer,
  fill,
  heading,
}: {
  assignmentId: string;
  submissionId: number;
  questionId: string;
  /** Null when nothing was recorded for this question. */
  answer: Answer | null;
  fill: boolean;
  /** Shown at the start of the toolbar, to save a line of its own. */
  heading: ReactNode;
}) {
  const paper = usePreferences((state) => state.gradingView === 'paper');
  // Where the shown view puts its controls. State, not a ref, because the
  // view has to render again once the element exists.
  const [toolbar, setToolbar] = useState<HTMLElement | null>(null);
  // Kept here so that a look at the answer does not ask again. Never stored.
  const [namesAllowed, setNamesAllowed] = useState(false);
  useGradingHotkeys([{ action: 'switchView', callback: switchGradingView }], {
    ignoreInputs: true,
    requireReset: true,
  });
  const imageUrl = answer?.response_image_url;
  return (
    <div className={cn(fill && 'lg:flex lg:min-h-0 lg:flex-1')}>
      {answer?.response_text && (
        <div
          key={questionId}
          className={cn(
            'mb-4',
            // Beside the picture, so the picture keeps the height.
            fill &&
              'lg:mb-0 lg:w-1/3 lg:min-w-0 lg:overflow-y-auto lg:border-e lg:p-4'
          )}
        >
          <h3 className="mb-1 text-sm leading-snug text-muted-foreground">
            Transcription
            <ReadingLabel answer={answer} />
          </h3>
          <GradingText>{answer.response_text}</GradingText>
        </div>
      )}
      <div
        key="frame"
        className={cn(
          'overflow-hidden border bg-muted/30',
          fill &&
            'lg:flex lg:min-h-0 lg:min-w-0 lg:flex-1 lg:flex-col lg:border-0'
        )}
      >
        <div
          className={cn(
            'flex flex-wrap items-center gap-2 border-b p-2',
            fill && 'lg:shrink-0 lg:py-0.5 lg:ps-4'
          )}
        >
          {heading}
          <ViewSwitch />
          {/* `contents`: the controls line up as if they were not in a box. */}
          <div ref={setToolbar} className="contents" />
        </div>
        {paper ? (
          <Suspense fallback={<PaneLoading label="Opening paper…" />}>
            <FullPaper
              assignmentId={assignmentId}
              submissionId={submissionId}
              questionId={questionId}
              fill={fill}
              toolbar={toolbar}
              namesAllowed={namesAllowed}
              onAllowNames={() => setNamesAllowed(true)}
            />
          </Suspense>
        ) : imageUrl ? (
          <AnswerCrop
            key={imageUrl}
            url={workspaceUrl(imageUrl)}
            width={answer.response_image_width}
            height={answer.response_image_height}
            submissionId={submissionId}
            questionId={questionId}
            fill={fill}
            toolbar={toolbar}
          />
        ) : (
          <p className="max-w-prose p-4 pb-8 text-muted-foreground">
            {answer
              ? 'Nothing to show for this question. The outline had no box for it when this submission was created. Use Tools → Mark answers to show where it is on this paper, or look at the full paper.'
              : 'No response recorded for this question.'}
          </p>
        )}
      </div>
    </div>
  );
}
