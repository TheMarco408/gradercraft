/**
 * Work in this window that a restart would lose, in words for the person. Most
 * pages guard their own unsaved edits when someone leaves them; what is found
 * here outlives its page.
 */
import { useIsMutating, useQueryClient } from '@tanstack/react-query';
import { useCallback, useSyncExternalStore } from 'react';
import { subscribeToWrites, writesInFlight } from '@/api/client';
import {
  rubricEditorChanged,
  type RubricEditorDraft,
} from '@/lib/rubric-editor-draft';

/** Each reason to wait before restarting; empty when there is none. */
export function useUnsavedWork(): string[] {
  const client = useQueryClient();
  const cache = client.getQueryCache();
  const subscribe = useCallback(
    (changed: () => void) => cache.subscribe(changed),
    [cache]
  );
  // Rubric edits are kept after their panel closes, until saved or discarded.
  const rubrics = () =>
    client
      .getQueriesData<RubricEditorDraft>({ queryKey: ['rubric-editor'] })
      .flatMap(([, draft]) => (draft ? [draft] : []));
  const unsavedRubric = useSyncExternalStore(subscribe, () =>
    rubrics().some((draft) => rubricEditorChanged(draft) || draft.aiDraft)
  );
  const draftingRubric = useSyncExternalStore(subscribe, () =>
    rubrics().some((draft) => draft.generation.status === 'running')
  );
  const sending = useSyncExternalStore(subscribeToWrites, writesInFlight);
  // Checking for and starting the update are not work to wait for.
  const mutating = useIsMutating({
    predicate: (mutation) => mutation.options.mutationKey?.[0] !== 'update',
  });
  return [
    ...(unsavedRubric
      ? [
          'A rubric has changes that are not saved. Open it, then save or discard them.',
        ]
      : []),
    ...(draftingRubric ? ['An AI rubric draft is still running.'] : []),
    ...(sending || mutating > 0 ? ['A change is still being saved.'] : []),
  ];
}
