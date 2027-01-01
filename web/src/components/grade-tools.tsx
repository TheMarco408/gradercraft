/**
 * The Tools menu at the top of the Grade page. It holds what a grader sets
 * once or needs now and then, so the answer gets the space. What must not be
 * missed stays beside it: the AI's progress, and that names are hidden.
 */
import { useId, useRef, useState, type ReactNode } from 'react';
import {
  ChevronDown,
  EyeOff,
  Keyboard,
  SquareDashedMousePointer,
  Users,
} from 'lucide-react';
import { useAiDrafts } from '@/hooks/use-ai-drafts';
import { useCanAssignGraders } from '@/hooks/use-can-assign-graders';
import { useGradingShortcutHints } from '@/hooks/use-grading-hotkeys';
import { usePreferences } from '@/stores/preferences';
import { AiDraftActions, AiDraftStatus } from './ai-drafts';
import { AnonymousGrading } from './anonymous-grading';
import { AssignGraders } from './assign-graders';
import { GradingShortcuts } from './grading-shortcuts';
import { PaperBoxesDialog } from './paper-boxes';
import { Button } from './ui/button';
import { Kbd } from './ui/kbd';
import {
  Popover,
  PopoverContent,
  PopoverTitle,
  PopoverTrigger,
} from './ui/popover';

/** Full width and aligned left, so the menu reads as a list. */
const item = 'w-full justify-start px-2';

/** Some lines of the menu under a small heading. */
function Group({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <div
      role="group"
      aria-labelledby={id}
      className="border-t py-2 last:pb-0 first-of-type:border-t-0 first-of-type:pt-0"
    >
      <p id={id} className="px-2 pb-1 text-xs text-muted-foreground">
        {title}
      </p>
      {children}
    </div>
  );
}

/** The menu and everything it opens. Without a `submissionId` there is no
 * paper to mark answers on, and that line is left out. */
export function GradeTools({
  assignmentId,
  submissionId,
  questionId,
}: {
  assignmentId: string;
  submissionId: number | undefined;
  questionId: string | undefined;
}) {
  // One value, because only one of these is ever open.
  const [open, setOpen] = useState<
    'menu' | 'shortcuts' | 'mark' | 'assign' | null
  >(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const anonymous = usePreferences((state) => state.anonymousGrading);
  const canAssign = useCanAssignGraders();
  const drafting = useAiDrafts(assignmentId);
  const { shortcut, shortcutAria } = useGradingShortcutHints();
  /** Opens or closes one part. A part that closes late must not close the
   * one that was opened in its place. */
  const change = (part: NonNullable<typeof open>) => (next: boolean) =>
    setOpen((now) => (next ? part : now === part ? null : now));
  return (
    <div className="flex flex-wrap items-center justify-end gap-x-3 gap-y-1">
      {anonymous && (
        <span className="flex items-center gap-1.5 text-sm text-muted-foreground">
          <EyeOff className="size-4" aria-hidden="true" />
          Names hidden
        </span>
      )}
      <AiDraftStatus drafting={drafting} />
      <Popover open={open === 'menu'} onOpenChange={change('menu')}>
        <PopoverTrigger ref={trigger} render={<Button variant="outline" />}>
          Tools <ChevronDown aria-hidden="true" />
        </PopoverTrigger>
        <PopoverContent align="end" className="p-2">
          <PopoverTitle className="sr-only">Grading tools</PopoverTitle>
          <Group title="View">
            <AnonymousGrading />
            <Button
              variant="ghost"
              className={item}
              aria-keyshortcuts={shortcutAria('showShortcuts')}
              onClick={() => setOpen('shortcuts')}
            >
              <Keyboard aria-hidden="true" /> Shortcuts
              {shortcut('showShortcuts') && (
                <Kbd className="ms-auto">{shortcut('showShortcuts')}</Kbd>
              )}
            </Button>
          </Group>
          {submissionId !== undefined && (
            <Group title="This paper">
              <Button
                variant="ghost"
                className={item}
                title="Show where the answers are on this paper, when the printed boxes do not"
                onClick={() => setOpen('mark')}
              >
                <SquareDashedMousePointer aria-hidden="true" /> Mark answers
              </Button>
            </Group>
          )}
          <Group title="Assignment">
            {canAssign && (
              <Button
                variant="ghost"
                className={item}
                onClick={() => setOpen('assign')}
              >
                <Users aria-hidden="true" /> Assign graders
              </Button>
            )}
            <AiDraftActions
              assignmentId={assignmentId}
              drafting={drafting}
              onStart={() => setOpen(null)}
            />
          </Group>
        </PopoverContent>
      </Popover>
      {/* Outside the menu, which takes its contents away when it closes. */}
      <GradingShortcuts
        open={open === 'shortcuts'}
        onOpenChange={change('shortcuts')}
        anchor={trigger}
      />
      {submissionId !== undefined && (
        <PaperBoxesDialog
          // Another paper starts afresh.
          key={submissionId}
          assignmentId={assignmentId}
          submissionId={submissionId}
          questionId={questionId}
          open={open === 'mark'}
          onOpenChange={change('mark')}
          finalFocus={trigger}
        />
      )}
      <AssignGraders
        assignmentId={assignmentId}
        open={open === 'assign'}
        onOpenChange={change('assign')}
        finalFocus={trigger}
      />
    </div>
  );
}
