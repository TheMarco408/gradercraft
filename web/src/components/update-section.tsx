/**
 * This computer → Updates: check whether a newer GraderCraft is published, then
 * update and restart where GraderCraft can replace itself (the desktop app), or
 * download its installer where it cannot.
 */
import {
  useIsMutating,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query';
import { Download, ExternalLink, RefreshCw, RotateCw } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { NetworkError } from '@/api/client';
import { computerQuery } from '@/api/help';
import {
  checkForUpdate,
  installing,
  installQuery,
  startUpdate,
  type UpdateCheck,
  type UpdateInstall,
} from '@/api/updates';
import { ErrorAlert } from '@/components/error-alert';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button, buttonVariants } from '@/components/ui/button';
import { useUnsavedWork } from '@/hooks/use-unsaved-work';
import { useUpdate } from '@/hooks/use-update';
import { formatSize } from '@/lib/format-size';
import { setPreference, usePreferences } from '@/stores/preferences';

/** How to install the file that was downloaded, on this system. */
function installSteps(downloadUrl: string) {
  return downloadUrl.endsWith('.dmg')
    ? 'When it has downloaded, quit GraderCraft, open the file, drag GraderCraft to Applications and choose Replace.'
    : 'When it has downloaded, quit GraderCraft and open the file.';
}

const CLOSING = 'GraderCraft is closing and will open again.';

/** How much of the download has arrived, from 0 to 100, if its size is known. */
function percentDone({ downloaded, total }: UpdateInstall) {
  return total
    ? Math.min(100, Math.floor((downloaded / total) * 100))
    : undefined;
}

/** The progress of an update under way. `closing`: the server has stopped. */
function Progress({
  state,
  closing,
}: {
  state: UpdateInstall;
  closing: boolean;
}) {
  if (closing) return <p className="text-sm">{CLOSING}</p>;
  const downloading = state.status === 'downloading';
  const percent = downloading ? percentDone(state) : undefined;
  const text = !downloading
    ? 'Installing…'
    : percent === undefined
      ? `Downloading… ${formatSize(state.downloaded)}`
      : `Downloading… ${percent}%`;
  return (
    <div className="grid gap-1 text-sm">
      <p>{text}</p>
      {/* Without `aria-valuenow` a progress bar means "busy, length unknown". */}
      <div
        role="progressbar"
        aria-label="Update progress"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent}
        aria-valuetext={text}
        className="h-2 overflow-hidden rounded-full bg-muted"
      >
        <div
          className={
            percent === undefined
              ? 'h-full animate-pulse bg-primary/60'
              : 'h-full bg-primary'
          }
          style={{ width: `${percent ?? 100}%` }}
        />
      </div>
    </div>
  );
}

/**
 * A newer version: what changed, and either Update and restart (with its
 * confirmation, progress and failures) or the installer to download.
 */
function NewerVersion({
  found,
  state,
  loading,
  closing,
}: {
  found: UpdateCheck;
  /** Unset until read, or when it could not be read. */
  state: UpdateInstall | undefined;
  /** Not yet known whether GraderCraft can update itself. */
  loading: boolean;
  closing: boolean;
}) {
  const client = useQueryClient();
  const [confirming, setConfirming] = useState(false);
  const unsaved = useUnsavedWork();
  const start = useMutation({
    mutationKey: ['update', 'install'],
    mutationFn: startUpdate,
    onSuccess: async (answer) => {
      // A read sent before the start must not replace the answer to it.
      await client.cancelQueries({ queryKey: installQuery.queryKey });
      client.setQueryData(installQuery.queryKey, answer);
    },
    // A refusal usually means something began to run: read what.
    onError: () =>
      client.invalidateQueries({ queryKey: installQuery.queryKey }),
  });
  const available = state?.available === true;
  const running = installing(state) || start.isPending;
  const failed = available && state.status === 'failed';
  const waiting = available && !running ? [...state.busy, ...unsaved] : [];
  const blocked = waiting.length > 0;
  // The download stays as the way out when updating failed.
  const download = !loading && (!available || failed) && found.download_url;

  return (
    <>
      <div className="grid gap-3 rounded-md border p-3 text-sm">
        <p className="font-medium">
          Version {found.latest_version} is available. You have version{' '}
          {found.current_version}.
        </p>
        <div className="flex flex-wrap gap-2">
          {available && (
            <Button
              disabled={running || blocked}
              aria-describedby={blocked ? 'update-waiting' : undefined}
              onClick={() => {
                start.reset();
                setConfirming(true);
              }}
            >
              <RotateCw aria-hidden="true" />
              {failed ? 'Try again' : 'Update and restart'}
            </Button>
          )}
          {download && (
            <a
              href={download}
              target="_blank"
              rel="noreferrer"
              className={buttonVariants({
                variant: available ? 'outline' : 'default',
              })}
            >
              <Download aria-hidden="true" />
              Download version {found.latest_version}
            </a>
          )}
          <a
            href={found.release_url}
            target="_blank"
            rel="noreferrer"
            className={buttonVariants({ variant: 'outline' })}
          >
            See what changed
            <ExternalLink aria-hidden="true" />
          </a>
        </div>
        {blocked && (
          <div id="update-waiting">
            <p>Before you can update:</p>
            <ul className="list-disc ps-5">
              {waiting.map((reason) => (
                <li key={reason} className="wrap-anywhere">
                  {reason}
                </li>
              ))}
            </ul>
          </div>
        )}
        {!loading && (
          <p className="text-muted-foreground">
            {available && !failed
              ? 'GraderCraft downloads the new version, closes and opens again.'
              : download
                ? installSteps(download)
                : !found.download_url &&
                  'There is no installer for this system; its page has the code.'}{' '}
            Your courses and grades are kept. A course opened in a newer version
            may not open in an older one again.
          </p>
        )}
      </div>
      {state && (installing(state) || closing) && (
        <Progress state={state} closing={closing} />
      )}
      {failed && (
        <ErrorAlert title="The update did not finish." error={state.message} />
      )}
      {start.error && (
        <ErrorAlert title="The update did not start." error={start.error} />
      )}
      <AlertDialog open={confirming} onOpenChange={setConfirming}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              Update to version {found.latest_version}?
            </AlertDialogTitle>
            <AlertDialogDescription>
              This closes GraderCraft and opens it again. Graders signed in at
              this computer, and anyone using another open GraderCraft window,
              should save their work first.
            </AlertDialogDescription>
          </AlertDialogHeader>
          {blocked && (
            <p role="status" className="text-sm">
              Something needs to finish or be saved first. Choose Cancel to see
              what.
            </p>
          )}
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              type="button"
              disabled={blocked}
              onClick={() => {
                setConfirming(false);
                start.mutate();
              }}
            >
              Update and restart
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

/** The whole section, or nothing for someone away from this computer. */
export function UpdateSection() {
  const { allowed, found } = useUpdate();
  const automatic = usePreferences((state) => state.checkForUpdates);
  const client = useQueryClient();
  const version = useQuery({ ...computerQuery, enabled: allowed }).data
    ?.app_version;
  const install = useQuery({
    ...installQuery,
    // Only while there is something to update to, or an update to follow.
    enabled: (query) =>
      allowed && (Boolean(found?.newer) || installing(query.state.data)),
  });
  const state = install.data;
  // The server stops to be replaced, so losing it during an update is expected.
  const closing = installing(state) && install.error instanceof NetworkError;
  const starting = useIsMutating({ mutationKey: ['update', 'install'] }) > 0;
  const updating = installing(state) || starting;
  // Once it answers again it may be the new version: ask for everything anew.
  const wasClosing = useRef(false);
  useEffect(() => {
    if (wasClosing.current && !closing) {
      void client.invalidateQueries({ queryKey: ['help', 'update'] });
      void client.invalidateQueries({ queryKey: computerQuery.queryKey });
    }
    wasClosing.current = closing;
  }, [closing, client]);
  const check = useMutation({
    mutationKey: ['update', 'check'],
    mutationFn: checkForUpdate,
    // The icon's dot reads the same answer.
    onSuccess: (answer) =>
      client.setQueriesData({ queryKey: ['help', 'update'] }, answer),
  });
  if (!allowed) return null;
  // What a screen reader is told: each step once, never every percent.
  const announcement = closing
    ? CLOSING
    : state?.status === 'downloading'
      ? 'Downloading the update.'
      : state?.status === 'installing'
        ? 'Installing the update.'
        : found?.newer
          ? `Version ${found.latest_version} is available.`
          : '';
  return (
    <section className="grid gap-3" aria-labelledby="computer-updates">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id="computer-updates" className="text-base font-semibold">
          Updates
        </h2>
        <Button
          size="sm"
          variant="outline"
          disabled={check.isPending || updating}
          onClick={() => check.mutate()}
        >
          <RefreshCw aria-hidden="true" />
          {check.isPending ? 'Checking…' : 'Check for updates'}
        </Button>
      </div>
      <p role="status" className="sr-only">
        {announcement}
      </p>
      {found?.newer ? (
        <NewerVersion
          found={found}
          state={state}
          loading={install.isPending}
          closing={closing}
        />
      ) : (
        <div role="status" className="grid gap-3">
          {found ? (
            <p className="text-sm">
              GraderCraft is up to date. You have version{' '}
              {found.current_version}.
            </p>
          ) : (
            version && <p className="text-sm">You have version {version}.</p>
          )}
        </div>
      )}
      {check.error && (
        <ErrorAlert
          title="The check for updates could not be made."
          error={check.error}
        />
      )}
      <label className="flex items-start gap-2 text-sm">
        <input
          type="checkbox"
          className="mt-0.5 size-4 accent-primary"
          checked={automatic}
          onChange={(event) =>
            setPreference('checkForUpdates', event.target.checked)
          }
        />
        <span>
          Check automatically
          <span className="block text-muted-foreground">
            About once a day while GraderCraft is open. A dot on the This
            computer icon means there is a new version. Checking asks GitHub for
            the newest version and sends nothing about you or your courses.
          </span>
        </span>
      </label>
    </section>
  );
}
