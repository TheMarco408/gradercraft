/**
 * The scan check's findings against the page groups on screen. The server
 * finds them; here they follow the teacher's unsaved edits, so a page turned
 * by hand or by Apply leaves the list at once.
 */
import type { ScanBatch } from '@/api/scans';
import type { PageGroup } from './scan-groups';

export type ScanFinding = ScanBatch['findings'][number];

/** The group whose pages are these, in any order. */
function paperOf(groups: PageGroup[], pages: number[]) {
  const wanted = new Set(pages);
  return groups.find(
    (group) =>
      group.pages.length === wanted.size &&
      group.pages.every((page) => wanted.has(page.number))
  );
}

/** The findings still true of these groups, each with the pages it is still
 * about. Pages that were left out have no problems. */
export function openFindings(
  findings: ScanFinding[],
  groups: PageGroup[],
  excluded: number[]
): ScanFinding[] {
  const rotations = new Map(
    groups.flatMap((group) =>
      group.pages.map((page) => [page.number, page.rotation ?? 0] as const)
    )
  );
  return findings.flatMap((finding) => {
    // Leaving pages out changes the count; each paper of the wrong length
    // still has its own warning.
    if (finding.kind === 'page_count' && excluded.length) return [];
    // About the whole scan, not some of its pages.
    if (!finding.pages.length) return [finding];
    if (finding.kind === 'page_order') {
      const paper = paperOf(groups, finding.pages);
      const now = paper?.pages.map((page) => page.number).join();
      // A paper split, joined or put in another order is a new question, which
      // the server answers when the groups are saved.
      return now === finding.pages.join() ? [finding] : [];
    }
    const pages = finding.pages.filter(
      (page) =>
        rotations.has(page) &&
        (finding.turn === null || rotations.get(page) !== finding.turn)
    );
    return pages.length ? [{ ...finding, pages }] : [];
  });
}

/** Whether Apply can put this right. */
export function canFix(finding: ScanFinding) {
  return finding.turn !== null || finding.order.length > 0;
}

/** The groups with this finding put right: the same edits as turning or moving
 * the pages by hand. */
export function fixFinding(
  groups: PageGroup[],
  finding: ScanFinding
): PageGroup[] {
  const { turn, order } = finding;
  if (turn !== null) {
    const turned = new Set(finding.pages);
    return groups.map((group) => ({
      ...group,
      pages: group.pages.map((page) =>
        turned.has(page.number) ? { ...page, rotation: turn } : page
      ),
    }));
  }
  const paper = paperOf(groups, order);
  if (!paper) return groups;
  const pages = [...paper.pages].sort(
    (a, b) => order.indexOf(a.number) - order.indexOf(b.number)
  );
  return groups.map((group) => (group === paper ? { ...group, pages } : group));
}
