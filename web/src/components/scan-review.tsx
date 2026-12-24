import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from 'react';
import { DragDropProvider } from '@dnd-kit/react';
import { isSortable, useSortable } from '@dnd-kit/react/sortable';
import {
  Accessibility,
  KeyboardSensor,
  type DragEndEvent,
  type DragStartEvent,
} from '@dnd-kit/dom';
import {
  ArrowRightLeft,
  CircleAlert,
  EyeOff,
  Ellipsis,
  Merge,
  Minus,
  Plus,
  RotateCw,
  Scissors,
  Settings2,
  SquarePlus,
  Undo2,
  X,
  ZoomIn,
} from 'lucide-react';
import { cn } from 'cn';
import {
  analyzeScan,
  arrangeScan,
  processScan,
  reviewScan,
  scanPageUrl,
  type ScanBatch,
  type ScanPage,
} from '@/api/scans';
import {
  excludePage,
  groupsFrom,
  mergeWithPrevious,
  movePage,
  nonempty,
  pageRanges,
  pageSignature,
  restorePage,
  rotatePages,
  splitBefore,
  thumbnailTransform,
  type PageGroup,
} from '@/lib/scan-groups';
import {
  displayOrder,
  excludePages,
  gatherAround,
  moveSelection,
  neighbour,
  newStudentFromSelection,
  pageMatchLabel,
  selectRange,
  shiftPage,
  startPaperAt,
  toggle,
  type Direction,
  type PageMatchLabel,
} from '@/lib/page-selection';
import {
  fixFinding,
  openFindings,
  type ScanFinding,
} from '@/lib/scan-findings';
import {
  DEFAULT_VERSION_LABEL,
  DETECT_VERSION_LABEL,
  inheritedVersionLabel,
} from '@/lib/scan-versions';
import { ScanFindings, type PaperWarning } from './scan-findings';
import { ScanPageDialog, type PreviewPage } from './scan-page-dialog';
import { SkipSplitCheck, UncheckedAreasWarning } from './scan-review-checks';
import { ScanSplitSettings } from './scan-split-settings';
import { VersionSelect } from './scan-version-select';
import { Button } from './ui/button';
import { Checkbox } from './ui/checkbox';
import { Label } from './ui/label';
import { Popover, PopoverContent, PopoverTrigger } from './ui/popover';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from './ui/dropdown-menu';

type Run = (action: () => Promise<ScanBatch>) => Promise<void>;

const accessibility = Accessibility.configure({
  announcements: {
    dragstart: ({ operation: { source } }: DragStartEvent) =>
      source ? `Picked up page ${source.id}.` : undefined,
    dragover: () => undefined,
    dragend: ({ operation: { source }, canceled }: DragEndEvent) =>
      canceled ? 'Move canceled.' : `Moved page ${source?.id}.`,
  },
});

/** Page thumbnail widths, smallest first (the organizer's page size). */
const pageSizes = ['w-16', 'w-24', 'w-36', 'w-52'] as const;
const pageSizeKey = 'gradercraft.organizer.pageSize';

function storedPageSize() {
  try {
    const stored = Number(localStorage.getItem(pageSizeKey));
    return stored >= 0 && stored < pageSizes.length ? stored : 1;
  } catch {
    return 1;
  }
}

const directions: Record<string, Direction> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ArrowUp: 'up',
  ArrowDown: 'down',
  Home: 'home',
  End: 'end',
};

function planKey(groups: PageGroup[], excluded: number[]) {
  return `${groups
    .map((group) =>
      group.pages.map((page) => `${page.number}:${page.rotation}`).join(',')
    )
    .join('|')}#${excluded.join(',')}`;
}

/** Split editor: every proposed submission is a row of page thumbnails. */
export function ScanReview({
  assignmentId,
  batch,
  versions,
  busy,
  run,
  apply,
  arranging = false,
  onClose,
}: {
  assignmentId: string;
  batch: ScanBatch;
  versions: string[];
  busy: boolean;
  run: Run;
  apply: (batch: ScanBatch) => void;
  /** A processed scan: pages move between its existing
   * submissions; none can be added, merged or emptied. */
  arranging?: boolean;
  onClose?: () => void;
}) {
  const [revision, setRevision] = useState(batch.revision);
  const [groups, setGroups] = useState(() => groupsFrom(batch));
  const [excluded, setExcluded] = useState(batch.excluded_pages);
  const [defaultVersion, setDefaultVersion] = useState(
    batch.assignment_version ?? versions[0] ?? ''
  );
  const [checked, setChecked] = useState(false);
  const [preview, setPreview] = useState<number | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const snapshot = useRef<PageGroup[] | null>(null);
  const [notice, setNotice] = useState('');
  // The organizer: selected pages, the Shift-click anchor, the page that
  // keyboard focus is on, and the selection being dragged as one.
  const [selected, setSelected] = useState<ReadonlySet<number>>(
    () => new Set()
  );
  const [anchor, setAnchor] = useState<number | null>(null);
  const [focused, setFocused] = useState<number | null>(null);
  const [moveOpen, setMoveOpen] = useState(false);
  const [draggingSelection, setDraggingSelection] = useState(false);
  const [pageSize, setPageSize] = useState(storedPageSize);
  // The last "New paper starts here": the plan before it and the plan it made.
  const [recut, setRecut] = useState<{
    before: PageGroup[];
    after: PageGroup[];
    changed: number;
    starts: number;
    head: 'previous' | 'own';
  } | null>(null);
  // The last Apply of the scan check: the plan before it and the one it made.
  const [fixed, setFixed] = useState<{
    before: PageGroup[];
    after: PageGroup[];
  } | null>(null);
  const dragOrder = useRef<number[] | null>(null);
  const pagesRef = useRef<HTMLOListElement>(null);
  const focusRequest = useRef<number | null>(null);

  useEffect(() => {
    const number = focusRequest.current;
    if (number === null) return;
    focusRequest.current = null;
    pagesRef.current
      ?.querySelector<HTMLElement>(`[data-page="${number}"]`)
      ?.focus();
  });

  // A saved or re-split scan replaces the local plan; keep chosen versions.
  if (revision !== batch.revision) {
    const chosen = new Map(
      groups.map((group) => [pageSignature(group.pages), group.version])
    );
    setRevision(batch.revision);
    setGroups(
      groupsFrom(batch).map((group) => ({
        ...group,
        version: chosen.get(pageSignature(group.pages)) ?? group.version,
      }))
    );
    setExcluded(batch.excluded_pages);
  }

  const saved = planKey(groupsFrom(batch), batch.excluded_pages);
  const dirty = planKey(groups, excluded) !== saved;
  const warnings = new Map(
    batch.groups.map((group) => [
      pageSignature(group.pages),
      group.scan_warnings,
    ])
  );
  const matched = new Map(
    batch.groups.map((group) => [
      pageSignature(group.pages),
      group.matched_version,
    ])
  );
  const findings = openFindings(batch.findings, groups, excluded);
  // What each flagged page says on its thumbnail.
  const flagged = new Map<number, string[]>();
  for (const finding of findings)
    for (const page of finding.pages)
      flagged.set(page, [...(flagged.get(page) ?? []), finding.detail]);
  const paperWarnings: PaperWarning[] = groups.flatMap((group, index) =>
    (warnings.get(pageSignature(group.pages)) ?? []).map((text) => ({
      title: `Submission ${index + 1}`,
      page: group.pages[0]?.number ?? 0,
      // The row's title already says which submission it is.
      text: text.replace(/^Submission: /, ''),
    }))
  );
  const needsCheck =
    findings.some((finding) => finding.must_check) || paperWarnings.length > 0;
  const previewPages: PreviewPage[] = [
    ...groups.flatMap((group, index) =>
      group.pages.map((page) => {
        const match = pageMatchLabel(batch, page.number, versions);
        return {
          ...page,
          label: `Submission ${index + 1} · Scan page ${page.number}${match ? ` · ${match.long}` : ''}`,
        };
      })
    ),
    ...excluded.map((number) => ({
      number,
      rotation: 0 as const,
      label: `Excluded · Scan page ${number}`,
    })),
  ];
  const pageCount = groups.reduce((sum, group) => sum + group.pages.length, 0);
  const order = displayOrder(groups);
  const present = new Set(order);
  // Pages left out or re-split away drop out of the selection.
  const selection = new Set([...selected].filter((page) => present.has(page)));
  const tabStop =
    focused !== null && present.has(focused) ? focused : (order[0] ?? null);

  /** After processing, every submission keeps at least one page; only the
   * pages of a removed submission may all move away. */
  function keepsSubmissions(next: PageGroup[]) {
    if (!arranging) return true;
    const ids = new Set(next.map((group) => group.id));
    const known = new Set(groups.map((group) => group.id));
    return (
      groups.every((group) => group.removed || ids.has(group.id)) &&
      next.every((group) => known.has(group.id))
    );
  }

  /** Applies a change to the groups; false when it was refused. */
  function edit(next: PageGroup[]) {
    if (!keepsSubmissions(next)) {
      setNotice(
        'Each submission keeps at least one page. To drop a submission, delete it on the Submissions page.'
      );
      return false;
    }
    setNotice('');
    setGroups(next);
    setChecked(false);
    return true;
  }

  /** Pages per paper: the scan's setting, else the most common paper length. */
  function paperSize() {
    if (batch.pages_per_submission) return batch.pages_per_submission;
    const counts = new Map<number, number>();
    for (const group of groups)
      counts.set(group.pages.length, (counts.get(group.pages.length) ?? 0) + 1);
    return [...counts].sort((a, b) => b[1] - a[1] || b[0] - a[0])[0]?.[0] ?? 1;
  }

  /** New paper starts here: re-cut this paper and every later one (one edit). */
  function startPaper(number: number) {
    const result = startPaperAt(groups, number, paperSize());
    if (!result) {
      setNotice(
        'A new paper cannot start here: this page already opens a paper, or too few pages follow it for the later papers.'
      );
      return;
    }
    if (!edit(result.groups)) return;
    setRecut({
      before: groups,
      after: result.groups,
      changed: result.changed,
      starts: result.starts,
      head: result.before,
    });
    focusPage(number);
  }

  /** Apply in the scan check: one edit, which Undo takes back. */
  function applyFix(finding: ScanFinding) {
    const after = fixFinding(groups, finding);
    if (edit(after)) setFixed({ before: groups, after });
  }

  function saveArrangement() {
    void run(async () => {
      const saved = await arrangeScan(
        assignmentId,
        batch,
        groups.map((group) => ({ key: group.id, pages: group.pages })),
        excluded
      );
      onClose?.();
      return saved;
    });
  }

  function focusPage(number: number) {
    focusRequest.current = number;
    setFocused(number);
  }

  /** The selection, or else the page keyboard focus is on. */
  function targets(): ReadonlySet<number> {
    if (selection.size) return selection;
    return focused !== null && present.has(focused)
      ? new Set([focused])
      : new Set();
  }

  function choose(
    number: number,
    keys: { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }
  ) {
    if (keys.shiftKey && anchor !== null && present.has(anchor)) {
      setSelected(selectRange(groups, anchor, number));
    } else if (keys.metaKey || keys.ctrlKey) {
      setSelected(toggle(selection, number));
      setAnchor(number);
    } else {
      setSelected(new Set([number]));
      setAnchor(number);
    }
    setFocused(number);
  }

  function moveTo(destination: number) {
    const chosen = targets();
    if (!chosen.size) return;
    edit(moveSelection(groups, chosen, destination));
    if (focused !== null && chosen.has(focused)) focusPage(focused);
  }

  function newStudent() {
    const chosen = targets();
    if (!chosen.size) return;
    edit(newStudentFromSelection(groups, chosen));
    // The page moved to a new row: keep keyboard focus on it, as Move to… does.
    if (focused !== null && chosen.has(focused)) focusPage(focused);
  }

  function rotateChosen() {
    const chosen = targets();
    if (chosen.size) edit(rotatePages(groups, chosen));
  }

  function leaveOut() {
    const chosen = targets();
    if (!chosen.size) return;
    // Focus goes on to the next page still in a submission.
    const next = order.find(
      (number) =>
        !chosen.has(number) &&
        order.indexOf(number) > order.indexOf(focused ?? -1)
    );
    if (!edit(excludePages(groups, chosen))) return;
    setExcluded([...excluded, ...chosen].sort((a, b) => a - b));
    setSelected(new Set());
    if (next !== undefined) focusPage(next);
  }

  function resize(step: -1 | 1) {
    const next = Math.min(pageSizes.length - 1, Math.max(0, pageSize + step));
    setPageSize(next);
    try {
      localStorage.setItem(pageSizeKey, String(next));
    } catch {
      // Private windows may refuse storage; the size still applies here.
    }
  }

  function onPageKey(event: ReactKeyboardEvent, number: number) {
    // Keys pressed on a page's own buttons are theirs.
    if (busy || event.target !== event.currentTarget) return;
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    const direction = directions[event.key];
    const command = event.metaKey || event.ctrlKey;
    // , and . (by key position, so any layout) move the page one place;
    // Alt+arrows would be the browser's Back and Forward.
    const shift = event.code === 'Comma' ? -1 : event.code === 'Period' ? 1 : 0;
    if (shift && !command && !event.altKey && !event.shiftKey) {
      edit(shiftPage(groups, number, shift));
      focusPage(number);
    } else if (direction && !event.altKey) {
      const next = neighbour(groups, number, direction);
      if (next === null) return;
      if (event.shiftKey) {
        const from = anchor !== null && present.has(anchor) ? anchor : number;
        setAnchor(from);
        setSelected(selectRange(groups, from, next));
      }
      focusPage(next);
    } else if (command && key === 'a') {
      setSelected(new Set(order));
    } else if (command || event.altKey) {
      return;
    } else if (key === ' ') {
      open(number);
    } else if (key === 'Enter') {
      setSelected(toggle(selection, number));
      setAnchor(number);
    } else if (key === 'r') {
      rotateChosen();
    } else if (key === 'p') {
      startPaper(number);
    } else if (key === 'm') {
      setMoveOpen(true);
    } else if (key === 'n' && !arranging) {
      newStudent();
    } else if (key === 'Delete' || key === 'Backspace') {
      leaveOut();
    } else if (key === 'Escape' && selection.size) {
      setSelected(new Set());
    } else {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  function open(number: number) {
    setPreview(previewPages.findIndex((page) => page.number === number));
  }

  async function create() {
    const chosen = new Map(
      groups.map((group) => [pageSignature(group.pages), group.version])
    );
    await run(async () => {
      let current = batch;
      if (dirty) {
        current = await reviewScan(
          assignmentId,
          batch,
          groups.map((group) => group.pages),
          excluded
        );
        apply(current);
        // Saving can surface new length warnings; show them before creating.
        const warned =
          current.findings.some((finding) => finding.must_check) ||
          current.groups.some((group) => group.scan_warnings.length);
        if (warned && !checked) return current;
      }
      return processScan(
        assignmentId,
        current,
        checked,
        defaultVersion,
        Object.fromEntries(
          current.groups.map((group) => [
            group.key,
            chosen.get(pageSignature(group.pages)) ?? null,
          ])
        )
      );
    });
  }

  return (
    <div className="gc-organizer grid gap-4">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <p className="min-w-0 flex-1 text-sm text-muted-foreground">
          <span className="font-medium text-foreground">
            {groups.length} {groups.length === 1 ? 'submission' : 'submissions'}
          </span>{' '}
          from {pageCount} {pageCount === 1 ? 'page' : 'pages'}
          {excluded.length > 0 && ` · ${excluded.length} excluded`}.{' '}
          {arranging
            ? 'Move pages between submissions: select pages, then drag them or use Move to.'
            : 'Click a page to select it (Shift for a range, Ctrl/⌘ to add), drag to move, or click between pages to split.'}
        </p>
        {!arranging && (
          <Popover open={settingsOpen} onOpenChange={setSettingsOpen}>
            <PopoverTrigger
              render={<Button variant="outline" size="lg" disabled={busy} />}
            >
              <Settings2 aria-hidden="true" />
              Re-split
            </PopoverTrigger>
            <PopoverContent>
              <ScanSplitSettings
                batch={batch}
                assignmentId={assignmentId}
                busy={busy}
                submitLabel="Re-split scan"
                note={
                  dirty
                    ? 'Replaces the current groups and discards your unsaved changes.'
                    : 'Replaces the current groups.'
                }
                onSubmit={(mode, pages) => {
                  setSettingsOpen(false);
                  void run(() => analyzeScan(assignmentId, batch, mode, pages));
                }}
              />
            </PopoverContent>
          </Popover>
        )}
      </div>

      {batch.message && (
        <p role="status" className="text-sm text-muted-foreground">
          {batch.message}
        </p>
      )}

      <ScanFindings
        findings={findings}
        papers={paperWarnings}
        busy={busy}
        onOpen={open}
        onApply={applyFix}
      />

      {fixed && groups === fixed.after && (
        <p role="status" className="flex flex-wrap items-center gap-2 text-sm">
          Applied.
          <Button
            variant="outline"
            size="xs"
            onClick={() => {
              setGroups(fixed.before);
              setFixed(null);
              setChecked(false);
            }}
          >
            <Undo2 aria-hidden="true" />
            Undo
          </Button>
        </p>
      )}

      <div
        role="toolbar"
        aria-label="Selected pages"
        className="gc-organizer-toolbar sticky top-0 z-10 -mx-4 flex flex-wrap items-center gap-2 border-b bg-card px-4 py-2"
      >
        <p className="mr-auto text-sm text-muted-foreground" role="status">
          {selection.size
            ? `${selection.size} ${selection.size === 1 ? 'page' : 'pages'} selected`
            : 'No pages selected'}
        </p>
        <DropdownMenu open={moveOpen} onOpenChange={setMoveOpen}>
          <DropdownMenuTrigger
            disabled={busy || !selection.size}
            render={
              <Button
                variant="outline"
                size="sm"
                data-tone="blue"
                title="Move the selected pages to another submission (M)"
              />
            }
          >
            <ArrowRightLeft aria-hidden="true" />
            Move to…
          </DropdownMenuTrigger>
          <DropdownMenuContent
            align="end"
            className="max-h-72 w-52 overflow-auto"
          >
            {groups.map((group, destination) => (
              <DropdownMenuItem
                key={group.id}
                onClick={() => moveTo(destination)}
              >
                Submission {destination + 1}
                {group.removed && ' (removed)'}
                <span className="ml-auto text-xs text-muted-foreground tabular-nums">
                  {group.pages.length} p.
                </span>
              </DropdownMenuItem>
            ))}
            {!arranging && (
              <>
                <DropdownMenuSeparator />
                <DropdownMenuItem onClick={() => moveTo(groups.length)}>
                  New submission at the end
                </DropdownMenuItem>
              </>
            )}
          </DropdownMenuContent>
        </DropdownMenu>
        {!arranging && (
          <Button
            variant="outline"
            size="sm"
            disabled={busy || !selection.size}
            data-tone="green"
            title="Make the selected pages one new submission (N)"
            onClick={newStudent}
          >
            <SquarePlus aria-hidden="true" />
            New submission
          </Button>
        )}
        <Button
          variant="outline"
          size="sm"
          disabled={busy || !selection.size}
          data-tone="violet"
          title="Rotate the selected pages clockwise (R)"
          onClick={rotateChosen}
        >
          <RotateCw aria-hidden="true" />
          Rotate
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={busy || !selection.size}
          data-tone="amber"
          title="Leave the selected pages out of every submission (Delete)"
          onClick={leaveOut}
        >
          <EyeOff aria-hidden="true" />
          Leave out
        </Button>
        <Button
          variant="ghost"
          size="sm"
          disabled={!selection.size}
          title="Clear the selection (Esc)"
          onClick={() => setSelected(new Set())}
        >
          <X aria-hidden="true" />
          Clear
        </Button>
        <div
          role="group"
          aria-label="Page size"
          className="flex items-center gap-1 border-l pl-2"
        >
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label="Smaller pages"
            disabled={pageSize === 0}
            onClick={() => resize(-1)}
          >
            <Minus aria-hidden="true" />
          </Button>
          <span className="text-xs text-muted-foreground">Page size</span>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label="Larger pages"
            disabled={pageSize === pageSizes.length - 1}
            onClick={() => resize(1)}
          >
            <Plus aria-hidden="true" />
          </Button>
        </div>
        <p className="basis-full text-xs text-muted-foreground">
          Keys on a page: arrows to go, Shift+arrows to select, Enter to select
          one, Space to preview, , and . to move a place, M move to, P a new
          paper starts here (the rest is re-cut), N new submission, R rotate,
          Delete leave out, Esc clear.
        </p>
      </div>

      {notice && (
        <p role="status" className="text-sm text-chart-4">
          {notice}
        </p>
      )}

      {recut && groups === recut.after && (
        <p role="status" className="flex flex-wrap items-center gap-2 text-sm">
          {recut.changed === 1
            ? '1 paper changes'
            : `${recut.changed} papers change`}
          : page {recut.after[recut.starts]?.pages[0]?.number} now starts
          submission {recut.starts + 1}
          {recut.head === 'previous'
            ? ', the pages before it joined the previous submission'
            : ''}
          , and the later submissions were cut again.
          <Button
            variant="outline"
            size="xs"
            onClick={() => {
              setGroups(recut.before);
              setRecut(null);
              setChecked(false);
            }}
          >
            <Undo2 aria-hidden="true" />
            Undo
          </Button>
        </p>
      )}

      <DragDropProvider
        // The organizer's own keys move pages; the drag library keeps the pointer.
        sensors={(defaults) =>
          defaults.filter((sensor) => sensor !== KeyboardSensor)
        }
        plugins={(defaults) =>
          defaults.map((plugin) =>
            plugin === Accessibility ? accessibility : plugin
          )
        }
        onDragStart={(event) => {
          snapshot.current = groups;
          const source = Number(event.operation.source?.id);
          // Dragging a selected page carries the rest of the selection.
          if (selection.has(source) && selection.size > 1) {
            dragOrder.current = order.filter((number) => selection.has(number));
            setDraggingSelection(true);
          }
        }}
        onDragOver={(event) => {
          const { source, target } = event.operation;
          // Reorder React state instead of letting dnd-kit move DOM nodes.
          event.preventDefault();
          if (!isSortable(source) || !isSortable(target)) return;
          if (source.id === target.id) return;
          // Entering another group past a page's center drops after it.
          const dragged = event.operation.shape?.current.center;
          const over = target.shape?.center;
          const after = !!dragged && !!over && dragged.x > over.x;
          setChecked(false);
          setGroups((current) => {
            const to = current.findIndex((group) =>
              group.pages.some((page) => page.number === target.id)
            );
            if (to === -1) return current;
            const pages = current[to].pages;
            const sameGroup = pages.some((page) => page.number === source.id);
            const index = pages.findIndex((page) => page.number === target.id);
            return movePage(
              current,
              Number(source.id),
              to,
              index + (!sameGroup && after ? 1 : 0),
              true
            );
          });
        }}
        onDragEnd={(event) => {
          const initial = snapshot.current;
          const carried = dragOrder.current;
          const source = Number(event.operation.source?.id);
          snapshot.current = null;
          dragOrder.current = null;
          setDraggingSelection(false);
          setGroups((current) => {
            if (event.canceled && initial) return initial;
            const placed = nonempty(current);
            const result = carried
              ? gatherAround(placed, source, carried)
              : placed;
            if (initial && !keepsSubmissions(result)) {
              setNotice(
                'Each submission keeps at least one page. To drop a submission, delete it on the Submissions page.'
              );
              return initial;
            }
            return result;
          });
        }}
      >
        <ol
          ref={pagesRef}
          className="gc-submissions divide-y border bg-background"
        >
          {groups.map((group, groupIndex) => (
            <GroupRow
              key={group.id}
              assignmentId={assignmentId}
              batchId={batch.id}
              group={group}
              groupIndex={groupIndex}
              groupCount={groups.length}
              versions={arranging ? [] : versions}
              arranging={arranging}
              defaultVersion={defaultVersion}
              matched={matched.get(pageSignature(group.pages)) ?? null}
              warned={!!warnings.get(pageSignature(group.pages))?.length}
              flagged={flagged}
              busy={busy}
              selection={selection}
              draggingSelection={draggingSelection}
              tabStop={tabStop}
              pageWidth={pageSizes[pageSize]}
              matchLabel={(number) => pageMatchLabel(batch, number, versions)}
              onChoose={choose}
              onPageKey={onPageKey}
              onFocusPage={setFocused}
              onPreview={open}
              onStartPaper={
                groupIndex < groups.length - 1 ||
                (groupIndex > 0 && !groups[groupIndex - 1].removed)
                  ? startPaper
                  : undefined
              }
              onSplit={(pageIndex) =>
                edit(splitBefore(groups, groupIndex, pageIndex))
              }
              onMerge={() => edit(mergeWithPrevious(groups, groupIndex))}
              onRotate={(numbers) => edit(rotatePages(groups, numbers))}
              onMove={(number, destination) =>
                edit(
                  movePage(
                    groups,
                    number,
                    destination,
                    groups[destination]?.pages.length ?? 0
                  )
                )
              }
              onExclude={(number) => {
                if (edit(excludePage(groups, number)))
                  setExcluded([...excluded, number].sort((a, b) => a - b));
              }}
              onVersion={(version) =>
                setGroups(
                  groups.map((item) =>
                    item.id === group.id ? { ...item, version } : item
                  )
                )
              }
            />
          ))}
        </ol>
      </DragDropProvider>

      {excluded.length > 0 && (
        <section
          className="grid gap-2"
          aria-labelledby={`excluded-${batch.id}`}
        >
          <h3 id={`excluded-${batch.id}`} className="text-sm font-medium">
            Excluded pages
          </h3>
          <p className="text-xs text-muted-foreground">
            These stay in the original PDF but are left out of every submission.
          </p>
          <ul className="flex flex-wrap gap-3">
            {excluded.map((number) => (
              <li key={number} className="grid w-20 gap-1">
                <button
                  type="button"
                  className="aspect-[17/22] overflow-hidden border bg-white opacity-60 hover:opacity-100"
                  onClick={() => open(number)}
                  aria-label={`Preview scan page ${number}`}
                >
                  <img
                    src={scanPageUrl(assignmentId, batch.id, number)}
                    alt=""
                    loading="lazy"
                    className="size-full object-contain"
                  />
                </button>
                <Button
                  variant="ghost"
                  size="xs"
                  disabled={busy}
                  aria-label={`Restore page ${number}`}
                  onClick={() => {
                    setExcluded(excluded.filter((page) => page !== number));
                    edit(restorePage(groups, number));
                  }}
                >
                  <Undo2 aria-hidden="true" />
                  Page {number}
                </Button>
              </li>
            ))}
          </ul>
        </section>
      )}

      {!arranging && <UncheckedAreasWarning assignmentId={assignmentId} />}

      {arranging ? (
        <div className="sticky bottom-0 z-10 -mx-4 flex flex-wrap items-center gap-x-5 gap-y-2 border-t bg-card px-4 py-3">
          <p className="min-w-0 flex-1 text-xs text-muted-foreground">
            Answers on moved pages are cut again. Their grades are kept and
            marked to check in Review grades. You can undo a move afterwards.
          </p>
          <Button variant="ghost" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button disabled={busy || !dirty} onClick={saveArrangement}>
            {busy ? 'Working…' : 'Save page moves'}
          </Button>
        </div>
      ) : (
        <div className="sticky bottom-0 z-10 -mx-4 flex flex-wrap items-center gap-x-5 gap-y-2 border-t bg-card px-4 py-3">
          {versions.length > 0 && (
            <VersionSelect
              id={`version-${batch.id}`}
              label={DEFAULT_VERSION_LABEL}
              versions={versions}
              value={defaultVersion}
              emptyLabel={DETECT_VERSION_LABEL}
              disabled={busy}
              onChange={(value) => setDefaultVersion(value ?? '')}
            />
          )}
          {needsCheck && (
            <Label className="flex min-h-8 items-center gap-2 text-sm leading-normal">
              <Checkbox
                checked={checked}
                disabled={busy}
                onCheckedChange={setChecked}
              />
              I reviewed the warnings
            </Label>
          )}
          <div className="ml-auto flex flex-wrap items-center gap-2">
            {dirty && (
              <>
                <span className="text-xs text-muted-foreground" role="status">
                  Unsaved changes
                </span>
                <Button
                  variant="ghost"
                  disabled={busy}
                  onClick={() => {
                    setGroups(
                      groupsFrom(batch).map((group) => ({
                        ...group,
                        version:
                          groups.find(
                            (item) =>
                              pageSignature(item.pages) ===
                              pageSignature(group.pages)
                          )?.version ?? group.version,
                      }))
                    );
                    setExcluded(batch.excluded_pages);
                  }}
                >
                  Discard
                </Button>
                <Button
                  variant="outline"
                  data-tone="blue"
                  disabled={busy}
                  onClick={() =>
                    void run(() =>
                      reviewScan(
                        assignmentId,
                        batch,
                        groups.map((group) => group.pages),
                        excluded
                      )
                    )
                  }
                >
                  Save split
                </Button>
              </>
            )}
            <Button
              disabled={busy || !groups.length || (needsCheck && !checked)}
              onClick={() => void create()}
            >
              {busy
                ? 'Working…'
                : `Create ${groups.length} ${groups.length === 1 ? 'submission' : 'submissions'}`}
            </Button>
          </div>
          <SkipSplitCheck disabled={busy} />
        </div>
      )}

      <ScanPageDialog
        assignmentId={assignmentId}
        batchId={batch.id}
        pages={previewPages}
        index={preview}
        onIndexChange={setPreview}
      />
    </div>
  );
}

function GroupRow({
  assignmentId,
  batchId,
  group,
  groupIndex,
  groupCount,
  versions,
  arranging,
  defaultVersion,
  matched,
  warned,
  flagged,
  busy,
  selection,
  draggingSelection,
  tabStop,
  pageWidth,
  matchLabel,
  onChoose,
  onPageKey,
  onFocusPage,
  onPreview,
  onStartPaper,
  onSplit,
  onMerge,
  onRotate,
  onMove,
  onExclude,
  onVersion,
}: {
  assignmentId: string;
  batchId: string;
  group: PageGroup;
  groupIndex: number;
  groupCount: number;
  versions: string[];
  arranging: boolean;
  defaultVersion: string;
  matched: string | null;
  /** The scan check lists something about this paper. */
  warned: boolean;
  flagged: Map<number, string[]>;
  busy: boolean;
  selection: ReadonlySet<number>;
  draggingSelection: boolean;
  tabStop: number | null;
  pageWidth: string;
  matchLabel: (number: number) => PageMatchLabel | null;
  onChoose: (
    number: number,
    keys: { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }
  ) => void;
  onPageKey: (event: ReactKeyboardEvent, number: number) => void;
  onFocusPage: (number: number) => void;
  onPreview: (number: number) => void;
  onStartPaper?: (number: number) => void;
  onSplit: (pageIndex: number) => void;
  onMerge: () => void;
  onRotate: (numbers: ReadonlySet<number>) => void;
  onMove: (number: number, destination: number) => void;
  onExclude: (number: number) => void;
  onVersion: (version: string | null) => void;
}) {
  const title = `Submission ${groupIndex + 1}`;
  return (
    <li
      className="gc-submission grid gap-x-8 gap-y-3 p-4 [contain-intrinsic-size:auto_11rem] [content-visibility:auto] @min-[48rem]:grid-cols-[11rem_minmax(0,1fr)]"
      aria-label={title}
    >
      <div className="gc-submission-head grid content-start gap-2 @min-[48rem]:sticky @min-[48rem]:top-4 @min-[48rem]:self-start">
        <div>
          <h3 className="text-sm font-medium">{title}</h3>
          {group.removed && (
            <p className="text-xs font-medium text-chart-4">
              Removed from submissions
            </p>
          )}
          <p className="text-xs text-muted-foreground">
            {group.pages.length} {group.pages.length === 1 ? 'page' : 'pages'} ·
            p. {pageRanges(group.pages.map((page) => page.number))}
          </p>
        </div>
        {warned && (
          <p className="flex gap-1.5 text-xs text-chart-4">
            <CircleAlert
              className="mt-px size-3.5 shrink-0"
              aria-hidden="true"
            />
            See the scan check
          </p>
        )}
        {versions.length > 0 && (
          <VersionSelect
            id={`version-${group.id}`}
            label="Version"
            versions={versions}
            value={group.version ?? ''}
            emptyLabel={
              matched
                ? `Matched (Version ${matched})`
                : inheritedVersionLabel(defaultVersion)
            }
            disabled={busy}
            stacked
            onChange={onVersion}
          />
        )}
        <div className="flex flex-wrap gap-2">
          {groupIndex > 0 && !arranging && (
            <Button
              variant="outline"
              size="sm"
              data-tone="blue"
              disabled={busy}
              onClick={onMerge}
              aria-label={`Merge ${title} with submission ${groupIndex}`}
            >
              <Merge aria-hidden="true" />
              Merge up
            </Button>
          )}
          <Button
            variant="outline"
            size="sm"
            data-tone="violet"
            disabled={busy}
            onClick={() =>
              onRotate(new Set(group.pages.map((page) => page.number)))
            }
            aria-label={`Rotate every page of ${title}`}
          >
            <RotateCw aria-hidden="true" />
            Rotate all
          </Button>
        </div>
      </div>
      {!group.pages.length ? (
        <p className="flex min-h-20 items-center border border-dashed px-3 text-xs text-muted-foreground">
          Empty. This submission is removed when you drop the page.
        </p>
      ) : (
        <ol className="flex flex-wrap content-start items-start gap-y-6 pb-4 select-none">
          {group.pages.map((page, index) => (
            <PageThumb
              key={page.number}
              assignmentId={assignmentId}
              batchId={batchId}
              page={page}
              index={index}
              group={group}
              groupIndex={groupIndex}
              groupCount={groupCount}
              arranging={arranging}
              flags={flagged.get(page.number)}
              busy={busy}
              selected={selection.has(page.number)}
              carried={draggingSelection && selection.has(page.number)}
              tabbable={tabStop === page.number}
              pageWidth={pageWidth}
              match={matchLabel(page.number)}
              onChoose={onChoose}
              onPageKey={onPageKey}
              onFocusPage={onFocusPage}
              onPreview={onPreview}
              onStartPaper={onStartPaper}
              onSplit={onSplit}
              onRotate={onRotate}
              onMove={onMove}
              onExclude={onExclude}
            />
          ))}
        </ol>
      )}
    </li>
  );
}

function PageThumb({
  assignmentId,
  batchId,
  page,
  index,
  group,
  groupIndex,
  groupCount,
  arranging,
  flags,
  busy,
  selected,
  carried,
  tabbable,
  pageWidth,
  match,
  onChoose,
  onPageKey,
  onFocusPage,
  onPreview,
  onStartPaper,
  onSplit,
  onRotate,
  onMove,
  onExclude,
}: {
  assignmentId: string;
  batchId: string;
  page: ScanPage;
  index: number;
  group: PageGroup;
  groupIndex: number;
  groupCount: number;
  arranging: boolean;
  flags?: string[];
  busy: boolean;
  selected: boolean;
  carried: boolean;
  tabbable: boolean;
  pageWidth: string;
  match: PageMatchLabel | null;
  onChoose: (
    number: number,
    keys: { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }
  ) => void;
  onPageKey: (event: ReactKeyboardEvent, number: number) => void;
  onFocusPage: (number: number) => void;
  onPreview: (number: number) => void;
  onStartPaper?: (number: number) => void;
  onSplit: (pageIndex: number) => void;
  onRotate: (numbers: ReadonlySet<number>) => void;
  onMove: (number: number, destination: number) => void;
  onExclude: (number: number) => void;
}) {
  const { ref, isDragging } = useSortable({
    id: page.number,
    index,
    group: group.id,
    type: 'scan-page',
    accept: 'scan-page',
    disabled: busy,
  });
  const label = [
    `Page ${page.number}`,
    match?.long,
    selected && 'selected',
    flags && `flagged: ${flags.join(' ')}`,
  ]
    .filter(Boolean)
    .join(', ');
  const next = group.pages[index + 1];

  return (
    <li
      ref={ref}
      className={cn(
        'flex outline-none',
        (isDragging || carried) && 'z-10 opacity-60'
      )}
    >
      <div
        data-page={page.number}
        tabIndex={tabbable ? 0 : -1}
        aria-label={label}
        aria-keyshortcuts="Enter Space M N P R Delete"
        className={cn(
          'group/page relative cursor-grab border bg-white outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring active:cursor-grabbing',
          pageWidth,
          flags && 'border-chart-4 ring-1 ring-chart-4',
          selected && 'border-primary ring-2 ring-primary'
        )}
        onKeyDown={(event) => onPageKey(event, page.number)}
        onFocus={(event) => {
          if (event.target === event.currentTarget) onFocusPage(page.number);
        }}
      >
        <img
          src={scanPageUrl(assignmentId, batchId, page.number)}
          alt=""
          loading="lazy"
          draggable={false}
          className={cn(
            'aspect-[17/22] w-full object-contain',
            selected && 'opacity-85'
          )}
          style={{ transform: thumbnailTransform(page.rotation) }}
          onClick={(event) => onChoose(page.number, event)}
          onDoubleClick={() => onPreview(page.number)}
        />
        {match && (
          <span
            className={cn(
              'pointer-events-none absolute top-0 left-0 px-1 text-xs tabular-nums',
              match.known
                ? 'bg-background/90 text-foreground'
                : 'bg-chart-4 text-background'
            )}
            title={match.long}
          >
            {match.short}
          </span>
        )}
        <span className="pointer-events-none absolute bottom-0 left-0 bg-foreground px-1.5 text-xs text-background tabular-nums">
          {page.number}
        </span>
        {flags && (
          <CircleAlert
            className="pointer-events-none absolute right-0.5 bottom-0.5 size-4 fill-card text-chart-4"
            aria-hidden="true"
          />
        )}
        <div className="absolute top-0.5 right-0.5 flex gap-0.5 bg-background opacity-0 group-focus-within/page:opacity-100 group-hover/page:opacity-100 has-aria-expanded:opacity-100 pointer-coarse:opacity-100">
          <Button
            variant="outline"
            size="icon-xs"
            disabled={busy}
            aria-label={`Preview page ${page.number}`}
            onClick={() => onPreview(page.number)}
          >
            <ZoomIn aria-hidden="true" />
          </Button>
          {index > 0 && onStartPaper && (
            <Button
              variant="outline"
              size="icon-xs"
              disabled={busy}
              title="New paper starts here (P)"
              aria-label={`New paper starts here at page ${page.number}`}
              onClick={() => onStartPaper(page.number)}
            >
              <Scissors className="-rotate-90" aria-hidden="true" />
            </Button>
          )}
          <Button
            variant="outline"
            size="icon-xs"
            disabled={busy}
            aria-label={`Rotate page ${page.number} clockwise`}
            onClick={() => onRotate(new Set([page.number]))}
          >
            <RotateCw aria-hidden="true" />
          </Button>
          <DropdownMenu>
            <DropdownMenuTrigger
              disabled={busy}
              render={
                <Button
                  variant="outline"
                  size="icon-xs"
                  aria-label={`More actions for page ${page.number}`}
                />
              }
            >
              <Ellipsis aria-hidden="true" />
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-52">
              {index > 0 && !arranging && (
                <DropdownMenuItem onClick={() => onSplit(index)}>
                  Start a new submission here
                </DropdownMenuItem>
              )}
              <DropdownMenuSub>
                <DropdownMenuSubTrigger>Move to</DropdownMenuSubTrigger>
                <DropdownMenuSubContent className="max-h-72 w-48 overflow-auto">
                  {Array.from({ length: groupCount }, (_, destination) => (
                    <DropdownMenuItem
                      key={destination}
                      disabled={destination === groupIndex}
                      onClick={() => onMove(page.number, destination)}
                    >
                      Submission {destination + 1}
                    </DropdownMenuItem>
                  ))}
                  {!arranging && (
                    <>
                      <DropdownMenuSeparator />
                      <DropdownMenuItem
                        onClick={() => onMove(page.number, groupCount)}
                      >
                        New submission
                      </DropdownMenuItem>
                    </>
                  )}
                </DropdownMenuSubContent>
              </DropdownMenuSub>
              <DropdownMenuSeparator />
              <DropdownMenuItem
                variant="destructive"
                onClick={() => onExclude(page.number)}
              >
                Exclude page
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>
      {next && arranging && <span className="w-6" aria-hidden="true" />}
      {next && !arranging && (
        <button
          type="button"
          disabled={busy}
          className="group/split relative w-6 cursor-pointer self-stretch outline-none disabled:cursor-default"
          aria-label={`Split before page ${next.number}`}
          onClick={() => onSplit(index + 1)}
        >
          <span className="absolute inset-y-0 left-1/2 -translate-x-1/2 border-l-2 border-dashed border-transparent group-hover/split:border-foreground group-focus-visible/split:border-ring group-disabled/split:border-transparent" />
          <span className="absolute top-1/2 left-1/2 flex size-6 -translate-1/2 items-center justify-center rounded-full bg-foreground text-background opacity-0 group-hover/split:opacity-100 group-focus-visible/split:opacity-100 group-disabled/split:opacity-0">
            <Scissors className="size-3.5 -rotate-90" aria-hidden="true" />
          </span>
          <span className="absolute top-full left-1/2 mt-0.5 -translate-x-1/2 text-xs font-medium whitespace-nowrap opacity-0 group-hover/split:opacity-100 group-focus-visible/split:opacity-100 group-disabled/split:opacity-0">
            Split here
          </span>
        </button>
      )}
    </li>
  );
}
