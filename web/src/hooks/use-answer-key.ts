/**
 * The answer key an open page shows: what its route loaded, kept up to date
 * when the key changes underneath it.
 */
import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { assignmentQAQuery, assignmentSourceQuery } from '@/api/queries';
import type { overviewRoute } from '@/router';

export type AnswerKeyData = typeof overviewRoute.types.loaderData;

/** The key's text and parsed form, always of the same save. */
export function useAnswerKey(data: AnswerKeyData) {
  const { assignment } = data;
  // Read through the queries, not only the route's first load, so a key that
  // changes while this page is open (imported answers, say) is shown.
  const qa = useQuery({
    ...assignmentQAQuery(assignment.id),
    initialData: data.qa,
  });
  const source = useQuery({
    ...assignmentSourceQuery(assignment.id),
    initialData: data.source,
  });
  // The text and its parsed form arrive separately. The editor must get the
  // two of the same save, so a new pair is taken only once both are read.
  const [key, setKey] = useState({ qa: data.qa, source: data.source });
  if (
    !qa.isFetching &&
    !source.isFetching &&
    !qa.isError &&
    !source.isError &&
    (key.qa !== qa.data || key.source !== source.data)
  )
    setKey({ qa: qa.data, source: source.data });
  return key;
}
