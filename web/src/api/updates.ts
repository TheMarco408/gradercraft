/**
 * Whether a newer GraderCraft is published, and installing it. The server asks
 * GitHub, only when told to, and remembers the answer for a day. The desktop
 * app can also download the new version and restart with it.
 */
import { queryOptions } from '@tanstack/react-query';
import { readData, serverClient } from './client';
import type { components } from './schema';

export type UpdateCheck = components['schemas']['UpdateCheck'];
export type UpdateInstall = components['schemas']['UpdateInstall'];

/** Whether an update is under way. */
export function installing(state: UpdateInstall | undefined) {
  return state?.status === 'downloading' || state?.status === 'installing';
}

/** Start the update. Refused (409) with the reason when it cannot start now. */
export async function startUpdate(): Promise<UpdateInstall> {
  return readData(await serverClient.POST('/api/help/update/install'));
}

/**
 * Whether this GraderCraft can replace itself, what keeps it from doing so now,
 * and how far an update has got. Read again often: every second during an
 * update (that is its progress), otherwise every two seconds where it can
 * update, so the button follows the work that is running.
 */
export const installQuery = queryOptions({
  // Not under ['help', 'update'], whose entries a new check overwrites.
  queryKey: ['help', 'update-install'],
  queryFn: async ({ signal }) =>
    readData(await serverClient.GET('/api/help/update/install', { signal })),
  staleTime: 0,
  refetchInterval: (query) => {
    const state = query.state.data;
    if (installing(state)) return 1000;
    return state?.available ? 2000 : false;
  },
  // Progress goes on while the person looks at another window.
  refetchIntervalInBackground: true,
  // The server stopping is part of an update; the next read is soon enough.
  retry: false,
});

/** Ask GitHub now. Fails with the reason, for example when offline. */
export async function checkForUpdate(): Promise<UpdateCheck> {
  return readData(await serverClient.POST('/api/help/update'));
}

/**
 * What is known about a newer version: the remembered answer, or null. With
 * `automatic`, GitHub is asked when there is no remembered answer.
 */
export function updateQuery(automatic: boolean) {
  return queryOptions({
    queryKey: ['help', 'update', { automatic }],
    queryFn: async ({ signal }): Promise<UpdateCheck | null> => {
      // Null is a real answer here, so `readData` is not needed.
      const { data } = await serverClient.GET('/api/help/update', { signal });
      return data ?? (automatic ? await checkForUpdate() : null);
    },
    // Looked at again now and then, for an app left open for days.
    staleTime: 60 * 60_000,
    refetchInterval: automatic ? 6 * 60 * 60_000 : false,
    // Being offline is normal: do not keep trying.
    retry: false,
  });
}
