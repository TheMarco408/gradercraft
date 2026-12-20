import { workspaceUrl } from '@/api/client';

const linkClass = 'text-foreground underline underline-offset-4';

/** The first choice for any AI action: the teacher's own assistant. */
export function AssistantLink({
  assignmentId,
  children = 'Ask your AI assistant',
}: {
  assignmentId: string;
  children?: string;
}) {
  return (
    <a
      href={workspaceUrl(`/assignments/${assignmentId}/assistant`)}
      className={linkClass}
    >
      {children}
    </a>
  );
}

/**
 * Shown in place of an AI button when no AI may read handwriting. The answer
 * picture stays, so grading by eye works.
 */
export function HandwritingAiOff({
  assignmentId,
  reason,
}: {
  assignmentId: string;
  reason: string;
}) {
  return (
    <p className="min-w-0 wrap-anywhere text-muted-foreground">
      {reason || 'Set up AI to read and grade handwriting'}.{' '}
      <a href={workspaceUrl('/setup')} className={linkClass}>
        Open Setup
      </a>{' '}
      or <AssistantLink assignmentId={assignmentId} />.
    </p>
  );
}
