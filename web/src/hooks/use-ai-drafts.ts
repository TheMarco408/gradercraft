/**
 * AI drafting of grades for one assignment, as the Grade page uses it: what
 * the AI is doing, and the actions to start, cancel and dismiss a run.
 */
import { useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  aiDraftJobQuery,
  cancelAiDrafts,
  dismissAiDrafts,
  planAiDrafts,
  startAiDrafts,
} from '@/api/queries';
import { errorMessage } from '@/lib/error-message';

/** The state and actions of AI drafting for one assignment. The part that is
 * always visible and the part in the Tools menu share it, so that an error
 * from a button in the menu still shows once the menu has closed. */
export function useAiDrafts(assignmentId: string) {
  const client = useQueryClient();
  const query = aiDraftJobQuery(assignmentId);
  const { data: job } = useQuery(query);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  // The server's question before answers leave this computer, or null.
  const [confirm, setConfirm] = useState<string | null>(null);

  async function attempt(action: () => Promise<void>) {
    setBusy(true);
    setError('');
    try {
      await action();
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setBusy(false);
    }
  }

  async function start() {
    setConfirm(null);
    client.setQueryData(query.queryKey, await startAiDrafts(assignmentId));
  }

  return {
    job,
    busy,
    error,
    confirm,
    /** Starts drafting, or asks first when answers would go to a cloud AI. */
    draft: () =>
      attempt(async () => {
        const plan = await planAiDrafts(assignmentId);
        if (plan.confirm) setConfirm(plan.confirm);
        else await start();
      }),
    accept: () => attempt(start),
    decline: () => setConfirm(null),
    cancel: () =>
      attempt(async () => {
        await cancelAiDrafts(assignmentId);
        await client.invalidateQueries({ queryKey: query.queryKey });
      }),
    dismiss: () =>
      attempt(async () => {
        await dismissAiDrafts(assignmentId);
        client.setQueryData(query.queryKey, null);
      }),
  };
}

export type AiDrafting = ReturnType<typeof useAiDrafts>;
