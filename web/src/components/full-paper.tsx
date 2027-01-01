/**
 * The full paper on the Grade page: every page the student handed in, to read
 * work outside the answer's box. Nothing can be changed here. It opens at the
 * question being graded, whose boxes are outlined.
 *
 * While grading is anonymous, this is where a name could be shown by mistake.
 * Two rules prevent it. What may be shown is worked out again in every
 * render, from the setting and the state of the places request, so there is
 * no moment in between. And pages are only shown while the places of the
 * name and ID on this very paper are known to be up to date.
 */
import { useLayoutEffect, useRef, useState, type CSSProperties } from 'react';
import { createPortal } from 'react-dom';
import { useQuery, type UseQueryResult } from '@tanstack/react-query';
import { EyeOff } from 'lucide-react';
import { cn } from 'cn';
import type { RegionBox } from '@/api/outline';
import {
  paperPdfUrl,
  paperPlacesQuery,
  type PaperPlaces,
} from '@/api/paper-boxes';
import { useGradingHotkeys } from '@/hooks/use-grading-hotkeys';
import { useFitScale, usePdfPages } from '@/hooks/use-pdf-pages';
import { nameCovers, type NameCover } from '@/lib/name-covers';
import { usePreferences } from '@/stores/preferences';
import { ErrorAlert } from './error-alert';
import { PaneLoading } from './loading';
import { PdfPageCanvas } from './pdf-pages';
import { OpenInNewTab, ZoomTools } from './response-toolbar';
import { Alert, AlertDescription, AlertTitle } from './ui/alert';
import { Button } from './ui/button';
import { stepZoom, useZoomKeys } from './zoom-control';

/**
 * What anonymous grading allows to be shown:
 * - `checking`: the places are being read, or read again after a change.
 * - `unknown`: nobody can say where the name is, so the grader has to agree.
 * - `covered`: the pages, with covers over the places that are known.
 */
function anonymousState(
  places: Pick<
    UseQueryResult<PaperPlaces>,
    'data' | 'fetchStatus' | 'isError' | 'isStale'
  >,
  namesAllowed: boolean
): 'checking' | 'unknown' | 'covered' {
  // The order matters: while a request runs, older places may still be there.
  if (places.fetchStatus !== 'idle') return 'checking';
  if (places.isError) return namesAllowed ? 'covered' : 'unknown';
  // Stale means that the assignment changed: a new request is about to start.
  if (!places.data || places.isStale) return 'checking';
  return places.data.identity_known || namesAllowed ? 'covered' : 'unknown';
}

/** Give it a `key` of the paper; see `StudentResponse`. */
export function FullPaper({
  assignmentId,
  submissionId,
  questionId,
  fill,
  toolbar,
  namesAllowed,
  onAllowNames,
}: {
  assignmentId: string;
  submissionId: number;
  questionId: string;
  /** Wide screens: take the height the parent leaves. */
  fill: boolean;
  /** The toolbar's place for this view's own controls, once it exists. */
  toolbar: HTMLElement | null;
  /** The grader agreed to see this paper though its name may show. */
  namesAllowed: boolean;
  onAllowNames: () => void;
}) {
  const anonymous = usePreferences((state) => state.anonymousGrading);
  const { data, fetchStatus, isError, isStale } = useQuery(
    paperPlacesQuery(assignmentId, submissionId)
  );
  const state = anonymous
    ? anonymousState({ data, fetchStatus, isError, isStale }, namesAllowed)
    : 'open';
  const boxes =
    data?.questions.find((question) => question.question_id === questionId)
      ?.boxes ?? [];
  const url = paperPdfUrl(assignmentId, submissionId);
  // The PDF itself has no covers, so while grading is anonymous there is no
  // link to it.
  const link = !anonymous && (
    <OpenInNewTab href={boxes[0] ? `${url}#page=${boxes[0].page}` : url} />
  );
  const size = cn('h-[65svh]', fill && 'lg:h-auto lg:min-h-0 lg:flex-1');
  if (state === 'unknown')
    return (
      <div className={cn('overflow-auto p-4', size)}>
        <Alert className="border-credit-partial/60 bg-credit-partial/10">
          <EyeOff aria-hidden="true" />
          <AlertTitle>The name may show on this paper</AlertTitle>
          <AlertDescription>
            GraderCraft does not know where the name is on this paper, so it
            cannot cover it. Mark answers can show it where the name is.
          </AlertDescription>
          <div className="col-start-2 mt-2">
            <Button variant="outline" onClick={onAllowNames}>
              Show the pages anyway
            </Button>
          </div>
        </Alert>
      </div>
    );
  // Nothing is known about this paper yet, so its pages do not even exist.
  if (state === 'checking' && !data)
    return (
      <div className={cn('flex', size)}>
        <PaneLoading label="Opening paper…" />
      </div>
    );
  return (
    <div className={cn('relative', size)}>
      <Pages
        key={url}
        url={url}
        questionId={questionId}
        boxes={boxes}
        covers={state === 'covered' ? nameCovers(data?.identity ?? []) : []}
        hidden={state === 'checking'}
        toolbar={toolbar}
      />
      {state === 'checking' && (
        // The words wait a moment: after each saved grade the places are read
        // again, usually too quickly for a message to be of use.
        <div className="absolute inset-0 flex animate-in delay-300 fill-mode-backwards fade-in">
          <PaneLoading label="Checking where the name is…" />
        </div>
      )}
      {link && toolbar && createPortal(link, toolbar)}
    </div>
  );
}

/** The scrolling pages with the question's outlines and the covers. While
 * `hidden`, they keep their place and zoom but cannot be seen. */
function Pages({
  url,
  questionId,
  boxes,
  covers,
  hidden,
  toolbar,
}: {
  url: string;
  questionId: string;
  boxes: RegionBox[];
  covers: NameCover[];
  hidden: boolean;
  toolbar: HTMLElement | null;
}) {
  const { pdf, ratios, naturalWidth, failed } = usePdfPages(url);
  const scroller = useRef<HTMLDivElement>(null);
  const pages = useRef<HTMLDivElement>(null);
  // Zoom 0 fits the width.
  const [zoom, setZoom] = useState(0);
  const fitScale = useFitScale(pages, zoom, pdf, naturalWidth);
  const scale = zoom || fitScale;

  // The middle of the view as fractions of all the pages, and the height of
  // all the pages it was measured with.
  const middle = useRef({ x: 0.5, y: 0, height: 0 });
  /** Notes what is in the middle of the view, after every scroll. */
  function noteMiddle() {
    const element = scroller.current;
    // When the pages just changed size, the browser may move the view before
    // the effect below has put it right: that is not a scroll by the grader.
    if (!element || element.scrollHeight !== middle.current.height) return;
    middle.current = {
      x: (element.scrollLeft + element.clientWidth / 2) / element.scrollWidth,
      y: (element.scrollTop + element.clientHeight / 2) / element.scrollHeight,
      height: element.scrollHeight,
    };
  }
  // Zooming, another layout or a dragged border must not lose the work being
  // read: when the pages have another size, the same place stays in view.
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element || !middle.current.height) return;
    const { x, y } = middle.current;
    middle.current.height = element.scrollHeight;
    element.scrollLeft = x * element.scrollWidth - element.clientWidth / 2;
    element.scrollTop = y * element.scrollHeight - element.clientHeight / 2;
  }, [scale]);

  const larger = stepZoom(scale, 1);
  const smaller = stepZoom(scale, -1);
  useGradingHotkeys(
    [
      { action: 'zoomIn', callback: () => setZoom(larger) },
      { action: 'zoomOut', callback: () => setZoom(smaller) },
      { action: 'fitImage', callback: () => setZoom(0) },
    ],
    { enabled: Boolean(pdf), ignoreInputs: true }
  );
  useZoomKeys(
    scroller,
    (direction) => setZoom(direction > 0 ? larger : smaller),
    () => setZoom(0)
  );

  // Go to the question's first box when it, or the question, is another one.
  // Only this area scrolls: `scrollIntoView` would move the page around it.
  const first = boxes[0];
  const target = first && `${first.page} ${first.bbox.join(' ')}`;
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element || !pdf) return;
    const outline = element.querySelector('[data-answer-box]');
    element.scrollTop = outline
      ? element.scrollTop +
        outline.getBoundingClientRect().top -
        element.getBoundingClientRect().top -
        // Some of the page above the box, to see where it is.
        element.clientHeight / 5
      : 0;
    middle.current = {
      x: 0.5,
      y: (element.scrollTop + element.clientHeight / 2) / element.scrollHeight,
      height: element.scrollHeight,
    };
  }, [pdf, questionId, target]);

  return (
    <>
      <div
        ref={scroller}
        onScroll={noteMiddle}
        className={cn(
          'custom-scrollbar h-full overflow-auto overscroll-contain bg-muted p-4 outline-none focus-visible:ring-1 focus-visible:ring-ring/50 focus-visible:ring-inset',
          hidden && 'invisible'
        )}
        // In the tab order, so the up and down keys can scroll it. Left and
        // right still change the student.
        tabIndex={0}
        role="region"
        aria-label="Full paper"
        aria-busy={!pdf && !failed}
      >
        {failed ? (
          <ErrorAlert error="Could not open this paper’s PDF. Choose Answer, then Full paper, to try again." />
        ) : !pdf ? (
          <PaneLoading label="Opening paper…" />
        ) : (
          <div
            ref={pages}
            className={cn('mx-auto grid gap-6', zoom === 0 && 'max-w-[54rem]')}
            style={
              zoom && naturalWidth
                ? { width: `${Math.round(naturalWidth * zoom)}px` }
                : undefined
            }
          >
            {ratios.map((ratio, index) => {
              const page = index + 1;
              return (
                <section
                  key={page}
                  aria-label={`Page ${page}`}
                  className="grid gap-1.5"
                >
                  <span className="text-xs text-muted-foreground tabular-nums">
                    Page {page} of {ratios.length}
                  </span>
                  <div
                    data-page={page}
                    // `isolate`: the layers inside stack among themselves.
                    className="relative isolate w-full overflow-hidden bg-white shadow-sm outline outline-black/10"
                    style={{ aspectRatio: `1 / ${ratio}` }}
                  >
                    <PdfPageCanvas
                      pdf={pdf}
                      page={page}
                      failure={`Page ${page} could not be drawn. Choose Answer, then Full paper, to try again.`}
                    />
                    {boxes
                      .filter((box) => box.page === page)
                      .map(({ bbox: [x, y, width, height] }, at) => (
                        <div
                          key={at}
                          data-answer-box
                          className="pointer-events-none absolute z-10 border-2 border-sky-700 bg-sky-500/5"
                          style={place(x, y, width, height)}
                        >
                          <span className="sr-only">
                            The answer being graded is here.
                          </span>
                        </div>
                      ))}
                    {covers
                      .filter((cover) => cover.page === page)
                      .map((cover, at) => (
                        // Over the outlines, and never see-through, not even
                        // in print, where browsers leave out backgrounds.
                        <div
                          key={at}
                          data-name-cover
                          className="absolute z-20 flex items-center justify-center overflow-hidden bg-neutral-800 text-sm font-medium text-white [print-color-adjust:exact]"
                          style={place(0, cover.top, 1, cover.height)}
                        >
                          Name hidden
                        </div>
                      ))}
                  </div>
                </section>
              );
            })}
          </div>
        )}
      </div>
      {toolbar &&
        createPortal(
          <ZoomTools
            percent={Math.round(scale * 100)}
            onZoomOut={
              pdf && smaller !== scale ? () => setZoom(smaller) : undefined
            }
            onFit={() => setZoom(0)}
            onZoomIn={
              pdf && larger !== scale ? () => setZoom(larger) : undefined
            }
          />,
          toolbar
        )}
    </>
  );
}

/** Places something on a page by fractions of the page's size. */
function place(
  x: number,
  y: number,
  width: number,
  height: number
): CSSProperties {
  return {
    left: `${x * 100}%`,
    top: `${y * 100}%`,
    width: `${width * 100}%`,
    height: `${height * 100}%`,
  };
}
