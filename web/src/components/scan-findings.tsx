/**
 * The scan check's list on the Scans page: what is wrong with a scan's pages,
 * the most serious first, with Apply where GraderCraft can put it right. Shown
 * in the split editor and on a paper uploaded for one student.
 */
import { CircleAlert } from 'lucide-react';
import { cn } from 'cn';
import { pageRanges } from '@/lib/scan-groups';
import { canFix, type ScanFinding } from '@/lib/scan-findings';
import { Button } from './ui/button';

/** What page matching said of one paper: missing, extra or mixed pages. */
export type PaperWarning = { title: string; page: number; text: string };

const names: Record<ScanFinding['kind'], string> = {
  turned: 'Turned',
  page_order: 'Page order',
  coarse: 'Low resolution',
  cut_off: 'Cut off',
  page_count: 'Page count',
  blank: 'Blank',
};

export function ScanFindings({
  findings,
  papers = [],
  busy = false,
  onOpen,
  onApply,
}: {
  findings: ScanFinding[];
  papers?: PaperWarning[];
  busy?: boolean;
  /** Shows a scanned page in full size. */
  onOpen: (page: number) => void;
  /** Puts a finding right; without it the list only informs. */
  onApply?: (finding: ScanFinding) => void;
}) {
  const count = findings.length + papers.length;
  if (!count) return null;
  // Findings nobody has to confirm, such as blank backs, stay quiet.
  const serious =
    papers.length > 0 || findings.some((finding) => finding.must_check);
  const row = 'flex flex-wrap items-center gap-x-2 gap-y-1';
  const link = 'underline underline-offset-4 hover:text-muted-foreground';
  const high = findings.filter((finding) => finding.severity === 'high');
  const others = findings.filter((finding) => finding.severity !== 'high');
  const items = (list: ScanFinding[]) =>
    list.map((finding) => (
      <li
        key={`${finding.kind}-${finding.severity}-${finding.turn}-${finding.pages.join()}`}
        className={row}
      >
        <span className="min-w-0">
          <span className="font-medium">{names[finding.kind]}</span>
          {finding.pages.length > 0 && (
            <>
              {', '}
              <button
                type="button"
                className={link}
                onClick={() => onOpen(finding.pages[0])}
              >
                {finding.pages.length === 1 ? 'page' : 'pages'}{' '}
                {pageRanges(finding.pages)}
              </button>
            </>
          )}
          : {finding.detail}
        </span>
        {onApply && canFix(finding) && (
          <Button
            variant="outline"
            size="xs"
            data-tone="green"
            disabled={busy}
            aria-label={`Apply: ${finding.turn === null ? 'put in order' : 'turn'} ${finding.pages.length === 1 ? 'page' : 'pages'} ${pageRanges(finding.pages)}`}
            onClick={() => onApply(finding)}
          >
            Apply
          </Button>
        )}
      </li>
    ));
  return (
    <section
      aria-label="Scan check"
      className={cn(
        'border p-3 text-sm',
        serious && 'border-chart-4/40 bg-chart-4/10'
      )}
    >
      <p className="flex items-center gap-2 font-medium">
        <CircleAlert
          className={cn(
            'size-4 shrink-0',
            serious ? 'text-chart-4' : 'text-muted-foreground'
          )}
          aria-hidden="true"
        />
        Scan check: {count} {count === 1 ? 'thing' : 'things'} to look at
      </p>
      <ul className="mt-2 grid max-h-56 gap-1.5 overflow-auto pl-6">
        {items(high)}
        {papers.map((paper) => (
          <li key={`${paper.page}-${paper.text}`} className={row}>
            <span className="min-w-0">
              <button
                type="button"
                className={link}
                onClick={() => onOpen(paper.page)}
              >
                {paper.title}
              </button>
              : {paper.text}
            </span>
          </li>
        ))}
        {items(others)}
      </ul>
    </section>
  );
}
