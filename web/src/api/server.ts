import { queryOptions } from '@tanstack/react-query';
import { readData, serverClient } from './client';
import type { components } from './schema';

export type ServerInfo = components['schemas']['ServerInfo'];

export const serverInfoQuery = queryOptions({
  queryKey: ['server'],
  queryFn: async ({ signal }) =>
    readData(await serverClient.GET('/api/server', { signal })),
  staleTime: Infinity,
});

/** Stop GraderCraft for every open course: the browser app's Quit. */
export async function quitServer() {
  // A failed request throws in the client's error middleware.
  await serverClient.POST('/api/server/quit');
}
