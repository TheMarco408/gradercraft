/** What is known about a newer GraderCraft, for the icon and its page. */
import { useQuery } from '@tanstack/react-query';
import { serverInfoQuery } from '@/api/server';
import { updateQuery } from '@/api/updates';
import { usePreferences } from '@/stores/preferences';

/**
 * `allowed` says whether this person may update GraderCraft: only the one at
 * the computer it runs on, who is also the only one who can quit it. `found`
 * is the last check's answer, if any; an automatic check that failed is
 * silent, because nobody asked for it.
 */
export function useUpdate() {
  const automatic = usePreferences((state) => state.checkForUpdates);
  const allowed = Boolean(useQuery(serverInfoQuery).data?.can_quit);
  const found = useQuery({ ...updateQuery(automatic), enabled: allowed }).data;
  return { allowed, found };
}
