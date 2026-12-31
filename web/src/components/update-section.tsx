/**
 * This computer → Updates: check whether a newer GraderCraft is published, and
 * download its installer. GraderCraft does not install it by itself.
 */
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Download, ExternalLink, RefreshCw } from 'lucide-react';
import { computerQuery } from '@/api/help';
import { checkForUpdate, type UpdateCheck } from '@/api/updates';
import { ErrorAlert } from '@/components/error-alert';
import { Button, buttonVariants } from '@/components/ui/button';
import { useUpdate } from '@/hooks/use-update';
import { setPreference, usePreferences } from '@/stores/preferences';

/** How to install the file that was downloaded, on this system. */
function installSteps(downloadUrl: string) {
  return downloadUrl.endsWith('.dmg')
    ? 'When it has downloaded, quit GraderCraft, open the file, drag GraderCraft to Applications and choose Replace.'
    : 'When it has downloaded, quit GraderCraft and open the file.';
}

/** A newer version: its installer, what changed, and what to do. */
function NewerVersion({ found }: { found: UpdateCheck }) {
  return (
    <div className="grid gap-3 rounded-md border p-3 text-sm">
      <p className="font-medium">
        Version {found.latest_version} is available. You have version{' '}
        {found.current_version}.
      </p>
      <div className="flex flex-wrap gap-2">
        {found.download_url && (
          <a
            href={found.download_url}
            target="_blank"
            rel="noreferrer"
            className={buttonVariants()}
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
      <p className="text-muted-foreground">
        {found.download_url
          ? installSteps(found.download_url)
          : 'There is no installer for this system; its page has the code.'}{' '}
        Your courses and grades are kept. A course opened in a newer version may
        not open in an older one again.
      </p>
    </div>
  );
}

/** The whole section, or nothing for someone away from this computer. */
export function UpdateSection() {
  const { allowed, found } = useUpdate();
  const automatic = usePreferences((state) => state.checkForUpdates);
  const client = useQueryClient();
  const version = useQuery({ ...computerQuery, enabled: allowed }).data
    ?.app_version;
  const check = useMutation({
    mutationFn: checkForUpdate,
    // The icon's dot reads the same answer.
    onSuccess: (answer) =>
      client.setQueriesData({ queryKey: ['help', 'update'] }, answer),
  });
  if (!allowed) return null;
  return (
    <section className="grid gap-3" aria-labelledby="computer-updates">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id="computer-updates" className="text-base font-semibold">
          Updates
        </h2>
        <Button
          size="sm"
          variant="outline"
          disabled={check.isPending}
          onClick={() => check.mutate()}
        >
          <RefreshCw aria-hidden="true" />
          {check.isPending ? 'Checking…' : 'Check for updates'}
        </Button>
      </div>
      <div role="status" className="grid gap-3">
        {found?.newer ? (
          <NewerVersion found={found} />
        ) : found ? (
          <p className="text-sm">
            GraderCraft is up to date. You have version {found.current_version}.
          </p>
        ) : (
          version && <p className="text-sm">You have version {version}.</p>
        )}
      </div>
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
