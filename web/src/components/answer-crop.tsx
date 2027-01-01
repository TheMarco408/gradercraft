/**
 * The scanned picture of one answer on the Grade page, with zoom and rotate.
 * `StudentResponse` draws the frame and the toolbar around it.
 */
import { useState, type CSSProperties } from 'react';
import { createPortal } from 'react-dom';
import { cn } from 'cn';
import { questionNumber } from '@/lib/question-number';
import {
  useGradingShortcutHints,
  useGradingHotkeys,
} from '@/hooks/use-grading-hotkeys';
import { RotateCw } from 'lucide-react';
import { Button } from './ui/button';
import { Skeleton } from './ui/skeleton';
import { OpenInNewTab, ZoomTools } from './response-toolbar';

/** With `fill` (wide screens only) it takes the height its parent leaves, and
 * Fit shows the whole answer instead of its full width. */
export function AnswerCrop({
  url,
  width,
  height,
  submissionId,
  questionId,
  fill = false,
  toolbar,
}: {
  url: string;
  width: number | null;
  height: number | null;
  submissionId: number;
  questionId: string;
  fill?: boolean;
  /** The toolbar's place for this view's own controls, once it exists. */
  toolbar: HTMLElement | null;
}) {
  const [state, setState] = useState<'loading' | 'loaded' | 'failed'>(
    'loading'
  );
  const [zoom, setZoom] = useState(1);
  const [rotation, setRotation] = useState(0);
  const { shortcut, shortcutAria } = useGradingShortcutHints();
  const rotate = () => setRotation((value) => (value + 90) % 360);
  const zoomIn = () => setZoom((value) => Math.min(3, value + 0.25));
  const zoomOut = () => setZoom((value) => Math.max(0.5, value - 0.25));
  const fit = () => {
    setZoom(1);
    setRotation(0);
  };
  useGradingHotkeys(
    [
      { action: 'zoomIn', callback: zoomIn },
      { action: 'zoomOut', callback: zoomOut },
      { action: 'fitImage', callback: fit },
      { action: 'rotateImage', callback: rotate },
    ],
    { enabled: state === 'loaded', ignoreInputs: true }
  );
  const ratio = width && height ? width / height : 4 / 3;
  const sideways = rotation % 180 !== 0;
  // Width divided by height as shown: a quarter turn swaps the two.
  const shownRatio = sideways ? 1 / ratio : ratio;
  return (
    <>
      {toolbar &&
        createPortal(
          <>
            <ZoomTools
              percent={Math.round(zoom * 100)}
              onZoomOut={zoom > 0.5 ? zoomOut : undefined}
              onFit={fit}
              onZoomIn={zoom < 3 ? zoomIn : undefined}
            />
            <Button
              variant="ghost"
              size="icon"
              aria-label="Rotate image"
              title={
                shortcut('rotateImage')
                  ? `Rotate image (${shortcut('rotateImage')})`
                  : 'Rotate image'
              }
              aria-keyshortcuts={shortcutAria('rotateImage')}
              onClick={rotate}
            >
              <RotateCw />
            </Button>
            <OpenInNewTab href={url} />
          </>,
          toolbar
        )}
      <div
        className={cn(
          'max-h-[65svh] overflow-auto overscroll-contain p-4 outline-none focus-visible:ring-1 focus-visible:ring-ring/50 focus-visible:ring-inset',
          // A size container, so the picture below can measure this height.
          fill &&
            'lg:[container-type:size] lg:max-h-none lg:min-h-0 lg:flex-1 lg:p-3'
        )}
        tabIndex={0}
        aria-label="Answer image. Scroll to inspect zoomed work."
        aria-busy={state === 'loading'}
      >
        {state === 'failed' ? (
          <Button variant="outline" onClick={() => setState('loading')}>
            Image unavailable. Retry
          </Button>
        ) : (
          <div
            style={
              {
                '--zoom': zoom,
                '--ratio': shownRatio,
                aspectRatio: shownRatio,
              } as CSSProperties
            }
            className={cn(
              'relative mx-auto w-[calc(100%*var(--zoom))]',
              // As wide as fits the height, but never under 36rem (or the
              // full width): a tall answer scrolls instead of turning tiny.
              fill &&
                'lg:w-[calc(min(100cqw,max(100cqh*var(--ratio),36rem))*var(--zoom))]'
            )}
          >
            {state === 'loading' && <Skeleton className="absolute inset-0" />}
            <img
              src={url}
              alt={`Scanned answer for submission ${submissionId}, question ${questionNumber(questionId)}`}
              onLoad={() => setState('loaded')}
              onError={() => setState('failed')}
              className="absolute top-1/2 left-1/2 max-w-none outline outline-black/10 dark:outline-white/10"
              style={{
                width: sideways ? `${ratio * 100}%` : '100%',
                transform: `translate(-50%, -50%) rotate(${rotation}deg)`,
              }}
            />
          </div>
        )}
      </div>
      <p role="status" className="sr-only">
        {state === 'failed'
          ? 'Image unavailable'
          : `Zoom ${Math.round(zoom * 100)} percent, rotation ${rotation} degrees`}
      </p>
    </>
  );
}
