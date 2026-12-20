import { workspaceUrl } from '@/api/client';

/** Whether a message says the AI isn't ready on this server. */
export function needsSetup(message: string | null | undefined) {
  return Boolean(
    message &&
    /AI isn't (set up|ready)|has no key|cloud AI|consent/i.test(message)
  );
}

/** A plain link, so it works outside the router (dialogs, tests). */
export function SetupLink({ className }: { className?: string }) {
  return (
    <a
      href={workspaceUrl('/setup')}
      className={`text-foreground underline underline-offset-4 ${className ?? ''}`}
    >
      Open Setup
    </a>
  );
}
