import type { Submission } from '@/api/queries';

/** Whether a person still has to say that this paper's student is right: it
 * was matched to the roster or read from the page, and nobody confirmed it. */
export const unconfirmed = (submission: Submission) =>
  submission.match_percent !== null || Boolean(submission.read_from_page);
