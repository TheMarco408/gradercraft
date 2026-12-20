import { useQuery } from '@tanstack/react-query';
import { aiSetupQuery } from '@/api/setup';

/**
 * Whether the built-in AI may read and grade handwriting (set up in Setup).
 * Unknown (still loading, or this person can't see Setup) counts as available:
 * the server refuses with the same reason when it isn't.
 */
export function useHandwritingAi() {
  const { data } = useQuery({
    ...aiSetupQuery,
    staleTime: 30_000,
    retry: false,
  });
  return {
    available: data?.handwriting_ai ?? true,
    kind: data?.handwriting_ai_kind ?? 'none',
    reason: data?.handwriting_ai_reason ?? '',
  };
}
