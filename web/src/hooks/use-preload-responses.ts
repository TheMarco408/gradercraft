/**
 * Gets the answers the grader is likely to open next before they are asked
 * for, so the Grade page can show them at once. Only reads: nothing is saved.
 * The page's loader still asks for the answer itself again when it opens, so
 * a grade shown is never an old one.
 */
import { useEffect } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { workspaceUrl } from '@/api/client';
import { answerQuery, questionsQuery } from '@/api/queries';

/** A response to get ready: one paper's answer to one question. */
type Response = { submission: number; question: string };

/**
 * Fetches each response's questions and answer into the query cache and its
 * picture into the browser's memory. `changedAt` is when the list of
 * submissions was last read: after a change to the assignment it moves, and
 * whatever the change made out of date is fetched again. A failure is ignored,
 * because opening the response loads it and reports any error.
 */
export function usePreloadResponses(
  assignmentId: string,
  responses: (Response | undefined)[],
  changedAt: number
) {
  const client = useQueryClient();
  // Text rather than the array, which is new on every render.
  const key = JSON.stringify(responses.filter(Boolean));
  useEffect(() => {
    // A short wait lets the response on screen load first.
    const timer = setTimeout(() => {
      for (const { submission, question } of JSON.parse(key) as Response[]) {
        void client.prefetchQuery(questionsQuery(assignmentId, submission));
        void client
          .fetchQuery(answerQuery(assignmentId, submission, question))
          .then(({ response_image_url }) => {
            if (response_image_url)
              new Image().src = workspaceUrl(response_image_url);
          })
          .catch(() => undefined);
      }
    }, 100);
    return () => clearTimeout(timer);
  }, [assignmentId, key, changedAt, client]);
}
