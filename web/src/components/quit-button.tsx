import { useMutation, useQuery } from '@tanstack/react-query';
import { Power } from 'lucide-react';
import { quitServer, serverInfoQuery } from '@/api/server';
import { ErrorAlert } from '@/components/error-alert';
import { SteadyLabel } from '@/components/steady-label';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';

/**
 * Stops GraderCraft when it was opened from the desktop icon, which leaves no
 * terminal to stop it from. Shown only to the person at this computer.
 */
export function QuitButton({ className }: { className?: string }) {
  const info = useQuery(serverInfoQuery);
  const quit = useMutation({ mutationFn: quitServer });
  if (!info.data?.can_quit) return null;
  if (quit.isSuccess) {
    return (
      <div
        role="status"
        className="fixed inset-0 z-50 grid place-items-center bg-background p-6 text-center"
      >
        <div className="max-w-sm space-y-2">
          <h1 className="text-lg font-semibold">GraderCraft has stopped</h1>
          <p className="text-sm text-muted-foreground">
            Your work is saved. You can close this tab. To open GraderCraft
            again, double-click its desktop icon.
          </p>
        </div>
      </div>
    );
  }
  return (
    <AlertDialog
      onOpenChange={(open, details) => {
        if (quit.isPending) return details.cancel();
        if (open) quit.reset();
      }}
    >
      <AlertDialogTrigger
        render={<Button variant="ghost" size="icon" className={className} />}
        title="Quit GraderCraft"
      >
        <Power aria-hidden="true" />
        <span className="sr-only">Quit GraderCraft</span>
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Quit GraderCraft?</AlertDialogTitle>
          <AlertDialogDescription>
            This stops GraderCraft for every open course and tab. Saved grades
            stay saved; running jobs get a few seconds to finish.
          </AlertDialogDescription>
        </AlertDialogHeader>
        {quit.isError && <ErrorAlert error={quit.error} />}
        <AlertDialogFooter>
          <AlertDialogCancel disabled={quit.isPending}>
            Cancel
          </AlertDialogCancel>
          <AlertDialogAction
            type="button"
            variant="warning"
            disabled={quit.isPending}
            onClick={() => quit.mutate()}
          >
            <SteadyLabel
              busy={quit.isPending}
              idle="Quit"
              working="Quitting…"
            />
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
