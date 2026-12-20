/**
 * The scanned picture of one answer on the Grade page, with zoom and rotate.
 */
import { useState, type CSSProperties, type ReactNode } from 'react';
import { cn } from 'cn';
import { questionNumber } from '@/lib/question-number';
import {
  useGradingShortcutHints,
  useGradingHotkeys,
} from '@/hooks/use-grading-hotkeys';
import { ExternalLink, RotateCw, ZoomIn, ZoomOut } from 'lucide-react';
import { Button } from './ui/button';
import { Skeleton } from './ui/skeleton';
import type { GradingAction } from '@/lib/grading-shortcuts';

/** With `fill` (wide screens only) it takes the height its parent leaves, and
 * Fit shows the whole answer instead of its full width. */
export function AnswerCrop({
  url,
  width,
  height,
  submissionId,
  questionId,
  fill = false,
  heading,
}: {
  url: string;
  width: number | null;
  height: number | null;
  submissionId: number;
  questionId: string;
  fill?: boolean;
  /** Shown at the start of the toolbar, to save a line of its own. */
  heading?: ReactNode;
}) {
  const [state, setState] = useState<'loading' | 'loaded' | 'failed'>(
    'loading'
  );
  const [zoom, setZoom] = useState(1);
  const [rotation, setRotation] = useState(0);
  const { shortcut, shortcutAria } = useGradingShortcutHints();
  const hint = (label: string, action: GradingAction) =>
    shortcut(action) ? `${label} (${shortcut(action)})` : label;
  const rotate = () => setRotation((value) => (value + 90) % 360);
  const zoomIn = () => setZoom((value) => Math.min(3, value + 0.25));
  const zoomOut = () => setZoom((value) => Math.max(0.5, value - 0.25));
  useGradingHotkeys(
    [
      { action: 'zoomIn', callback: zoomIn },
      { action: 'zoomOut', callback: zoomOut },
      {
        action: 'fitImage',
        callback: () => {
          setZoom(1);
          setRotation(0);
        },
      },
      { action: 'rotateImage', callback: rotate },
    ],
    { enabled: state === 'loaded', ignoreInputs: true }
  );
  const ratio = width && height ? width / height : 4 / 3;
  const sideways = rotation % 180 !== 0;
  // Width divided by height as shown: a quarter turn swaps the two.
  const shownRatio = sideways ? 1 / ratio : ratio;
  return (
    <div
      className={cn(
        'overflow-hidden border bg-muted/30',
        fill && 'lg:flex lg:min-h-0 lg:flex-1 lg:flex-col lg:border-0'
      )}
    >
      <div
        className={cn(
          'flex flex-wrap items-center gap-2 border-b p-2',
          fill && 'lg:shrink-0 lg:py-0.5 lg:ps-4'
        )}
      >
        {heading}
        <Button
          variant="ghost"
          size="icon"
          aria-label="Zoom out"
          title={hint('Zoom out', 'zoomOut')}
          aria-keyshortcuts={shortcutAria('zoomOut')}
          disabled={zoom <= 0.5}
          onClick={zoomOut}
        >
          <ZoomOut />
        </Button>
        <Button
          variant="ghost"
          onClick={() => {
            setZoom(1);
            setRotation(0);
          }}
          title={hint('Fit image', 'fitImage')}
          aria-keyshortcuts={shortcutAria('fitImage')}
        >
          {Math.round(zoom * 100)}% · Fit
        </Button>
        <Button
          variant="ghost"
          size="icon"
          aria-label="Zoom in"
          title={hint('Zoom in', 'zoomIn')}
          aria-keyshortcuts={shortcutAria('zoomIn')}
          disabled={zoom >= 3}
          onClick={zoomIn}
        >
          <ZoomIn />
        </Button>
        <Button
          variant="ghost"
          size="icon"
          aria-label="Rotate image"
          title={hint('Rotate image', 'rotateImage')}
          aria-keyshortcuts={shortcutAria('rotateImage')}
          onClick={rotate}
        >
          <RotateCw />
        </Button>
        <a
          className="ms-auto flex min-h-10 items-center gap-2 px-2 text-sm hover:underline hover:underline-offset-4"
          href={url}
          target="_blank"
          rel="noreferrer"
        >
          Open image <ExternalLink size={14} aria-hidden="true" />
        </a>
      </div>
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
    </div>
  );
}
