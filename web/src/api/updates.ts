/**
 * Whether a newer GraderCraft is published. The server asks GitHub, only when
 * told to, and remembers the answer for a day.
 */
import { queryOptions } from '@tanstack/react-query';
import { readData, serverClient } from './client';
import type { components } from './schema';

export type UpdateCheck = components['schemas']['UpdateCheck'];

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
