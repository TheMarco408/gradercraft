/** Which rows the Needs a look list shows, and who each one is about. */
import type { NeedsLook } from '@/api/needs-look';
import { searchable } from '@/lib/search';

const severityRank = { high: 0, medium: 1, low: 2 } as const;

/** Who a row is about. While grading is anonymous, only the paper's number. */
export function needsLookWho(entry: NeedsLook, anonymous: boolean) {
  const name = anonymous ? '' : entry.student_name;
  if (name) return name;
  return entry.submission_id === null
    ? 'Student without a submission'
    : `Submission ${entry.submission_id}`;
}

/**
 * The rows to show. The server sorts by student name; while grading is
 * anonymous that order would hint at who is who, so papers go by number. A
 * student without a paper is only a name, so those are left out then.
 */
export function needsLookRows(
  entries: NeedsLook[],
  anonymous: boolean,
  search: string
) {
  const rows = anonymous
    ? entries
        .filter((entry) => entry.submission_id !== null)
        .toSorted(
          (a, b) =>
            severityRank[a.severity] - severityRank[b.severity] ||
            a.submission_id! - b.submission_id!
        )
    : entries;
  return rows.filter(
    (entry) =>
      !search ||
      [
        needsLookWho(entry, anonymous),
        anonymous ? '' : entry.student_id,
        entry.submission_id === null ? '' : `#${entry.submission_id}`,
      ].some((field) => searchable(field).includes(search))
  );
}
