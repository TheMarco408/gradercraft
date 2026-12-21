import type { QueryClient } from '@tanstack/react-query';
import { client, readData, workspaceUrl } from './client';
import { rosterQuery } from './roster';
import { workspaceQuery } from './workspace';

/** Subscribe before starting route loads so a change cannot fall between them. */
export async function observeWorkspace(queries: QueryClient) {
  const info = readData(await client.GET('/api/workspace'));
  queries.setQueryData(workspaceQuery.queryKey, info);
  const events = new EventSource(
    workspaceUrl(`/api/events?after=${info.event_cursor}`)
  );
  const pending = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  events.onmessage = (message) => {
    const value: unknown = JSON.parse(message.data);
    if (
      typeof value === 'object' &&
      value !== null &&
      'kind' in value &&
      value.kind === 'roster'
    ) {
      void queries.invalidateQueries({ queryKey: rosterQuery.queryKey });
      // Who is on the roster decides which students and papers need a look.
      void queries.invalidateQueries({
        predicate: ({ queryKey }) =>
          queryKey[2] === 'needs-look' || queryKey[2] === 'hand-back-check',
      });
      return;
    }
    if (
      typeof value !== 'object' ||
      value === null ||
      !('assignment_id' in value) ||
      typeof value.assignment_id !== 'string'
    )
      return;
    pending.add(value.assignment_id);
    timer ??= setTimeout(() => {
      for (const id of pending)
        void queries.invalidateQueries({ queryKey: ['assignments', id] });
      pending.clear();
      timer = undefined;
      void queries.invalidateQueries({
        queryKey: ['assignments'],
        exact: true,
      });
      void queries.invalidateQueries({ queryKey: ['assignment-summaries'] });
      void queries.invalidateQueries({ queryKey: ['feedback-jobs'] });
    }, 16);
  };
  return () => {
    clearTimeout(timer);
    events.close();
  };
}
