/**
 * The Grade page's main button, which goes on to the next answer to grade.
 * It usually reads Next ungraded or Next question. On an answer whose AI
 * grade nobody has reviewed yet it reads Confirm & next: it confirms the AI
 * grade (or saves the person's change to it) and then goes on, as the
 * save-and-next shortcut does.
 */
import type { Answer } from '@/api/queries';
import { useGradingShortcutHints } from '@/hooks/use-grading-hotkeys';
import { parseAiDraft } from '@/lib/ai-draft';
import { Button } from './ui/button';
import { Kbd } from './ui/kbd';

/** At the end of the bar's second row, or as wide as a very narrow bar allows.
 * `@` sizes are those of the bar, which the Grade page makes a container. */
const place = 'ms-auto @max-md:flex-1';

/** The button for the open `answer`. `onNextUngraded` opens the next
 * student's ungraded answer to this question, and `onNextQuestion` the next
 * question once this one is all graded; each is undefined when there is
 * none. `onConfirmAndNext` runs the grading panel's save-and-next. */
export function GradeNextButton({
  answer,
  navigating,
  onNextUngraded,
  onNextQuestion,
  onConfirmAndNext,
}: {
  answer: Answer | null | undefined;
  navigating: boolean;
  onNextUngraded: (() => void) | undefined;
  onNextQuestion: (() => void) | undefined;
  onConfirmAndNext: () => void;
}) {
  const { shortcut, shortcutAria } = useGradingShortcutHints();
  const aiDraft = answer ? parseAiDraft(answer.analysis) : null;
  if (aiDraft !== null && !aiDraft.reviewed)
    return (
      <Button
        className={place}
        disabled={navigating}
        onClick={onConfirmAndNext}
        aria-keyshortcuts={shortcutAria('saveAndNext')}
      >
        Confirm &amp; next{' '}
        {shortcut('saveAndNext') && <Kbd>{shortcut('saveAndNext')}</Kbd>}
      </Button>
    );
  if (onNextUngraded)
    return (
      <Button
        className={place}
        disabled={navigating}
        onClick={onNextUngraded}
        aria-keyshortcuts={shortcutAria('nextUngraded')}
      >
        Next ungraded{' '}
        {shortcut('nextUngraded') && <Kbd>{shortcut('nextUngraded')}</Kbd>}
      </Button>
    );
  if (onNextQuestion)
    return (
      <Button className={place} disabled={navigating} onClick={onNextQuestion}>
        Next question{' '}
        {shortcut('nextQuestion') && <Kbd>{shortcut('nextQuestion')}</Kbd>}
      </Button>
    );
  return (
    <Button
      className={place}
      disabled
      title="No other ungraded responses to this question"
    >
      Next ungraded
    </Button>
  );
}
