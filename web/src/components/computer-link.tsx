/**
 * The way to the This computer page: an icon beside the Appearance button, in
 * the sidebar and on the start-up page, so that it needs no course. A dot on it
 * means a newer GraderCraft is published.
 */
import { Link } from '@tanstack/react-router';
import { useQuery } from '@tanstack/react-query';
import { MonitorCheck } from 'lucide-react';
import { cn } from 'cn';
import { authQuery, isInstructor } from '@/api/auth';
import { workspaceBase } from '@/api/client';
import { serverInfoQuery } from '@/api/server';
import { buttonVariants } from '@/components/ui/button';
import { useUpdate } from '@/hooks/use-update';

/** The icon, or nothing for someone the server would refuse the checks. */
export function ComputerLink({
  className,
  onClick,
}: {
  className?: string;
  onClick?: () => void;
}) {
  const auth = useQuery(authQuery).data;
  const server = useQuery(serverInfoQuery).data;
  // Inside a course its instructors may look; outside one, only the person at
  // this computer, who is also the only one who can quit the server.
  const allowed = workspaceBase ? isInstructor(auth) : server?.can_quit;
  const newer = useUpdate().found?.newer;
  if (!allowed) return null;
  const label = newer ? 'This computer: update available' : 'This computer';
  return (
    <Link
      to="/computer"
      onClick={onClick}
      title={label}
      aria-label={label}
      className={cn(
        buttonVariants({ variant: 'ghost', size: 'icon', className }),
        'relative'
      )}
      activeProps={{ 'aria-current': 'page' }}
    >
      <MonitorCheck aria-hidden="true" />
      {newer && (
        <span
          aria-hidden="true"
          className="absolute top-1 right-1 size-2 rounded-full bg-primary"
        />
      )}
    </Link>
  );
}
