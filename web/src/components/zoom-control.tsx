import { useEffect, useRef, type RefObject } from 'react';
import { Maximize2, Minus, Plus } from 'lucide-react';
import { Button } from './ui/button';

/** Zoom factors the control steps through. 0 (not listed) means fit width. */
export const zoomSteps = [
  0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3,
];

const epsilon = 0.005;

/** The next step above (or below) `scale`, or `scale` itself at the ends. */
export function stepZoom(scale: number, direction: 1 | -1): number {
  if (direction > 0) {
    return zoomSteps.find((step) => step > scale + epsilon) ?? scale;
  }
  return (
    [...zoomSteps].reverse().find((step) => step < scale - epsilon) ?? scale
  );
}

/**
 * Ctrl/Cmd with + / - / 0 or the wheel zooms while focus or the pointer is
 * inside `target`. Anywhere else the browser's own zoom is left alone.
 * `zoomBy` and `reset` may change identity every render.
 */
export function useZoomKeys(
  target: RefObject<HTMLElement | null>,
  zoomBy: (direction: 1 | -1) => void,
  reset: () => void
) {
  const handlers = useRef({ zoomBy, reset });
  useEffect(() => {
    handlers.current = { zoomBy, reset };
  });
  useEffect(() => {
    let pointerInside = false;
    const element = target.current;
    const onEnter = () => {
      pointerInside = true;
    };
    const onLeave = () => {
      pointerInside = false;
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
      const current = target.current;
      if (!current) return;
      const active = document.activeElement;
      if (!pointerInside && !(active && current.contains(active))) return;
      if (event.key === '=' || event.key === '+') handlers.current.zoomBy(1);
      else if (event.key === '-' || event.key === '_')
        handlers.current.zoomBy(-1);
      else if (event.key === '0') handlers.current.reset();
      else return;
      event.preventDefault();
    };
    // A trackpad pinch sends many small wheel events: one step at most
    // every 150 ms, so a pinch does not race to the end of the range.
    let lastWheel = 0;
    const onWheel = (event: WheelEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.deltaY === 0) return;
      event.preventDefault();
      if (event.timeStamp - lastWheel < 150) return;
      lastWheel = event.timeStamp;
      handlers.current.zoomBy(event.deltaY < 0 ? 1 : -1);
    };
    element?.addEventListener('pointerenter', onEnter);
    element?.addEventListener('pointerleave', onLeave);
    element?.addEventListener('wheel', onWheel, { passive: false });
    document.addEventListener('keydown', onKeyDown);
    return () => {
      element?.removeEventListener('pointerenter', onEnter);
      element?.removeEventListener('pointerleave', onLeave);
      element?.removeEventListener('wheel', onWheel);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [target]);
}

/**
 * Zoom buttons: out, percent (click to fit width), in, fit width.
 * `zoom` is 0 for fit width; `scale` is the scale actually shown.
 */
export function ZoomControl({
  zoom,
  scale,
  onZoomChange,
  keysTarget,
}: {
  zoom: number;
  scale: number;
  onZoomChange: (zoom: number) => void;
  /** When given, the keyboard and wheel shortcuts act inside this element. */
  keysTarget?: RefObject<HTMLElement | null>;
}) {
  const fallback = useRef<HTMLElement | null>(null);
  const base = scale || 1;
  const zoomBy = (direction: 1 | -1) => onZoomChange(stepZoom(base, direction));
  useZoomKeys(keysTarget ?? fallback, zoomBy, () => onZoomChange(0));
  const canZoomOut = stepZoom(base, -1) !== base;
  const canZoomIn = stepZoom(base, 1) !== base;
  const button = 'size-8 min-h-8 p-0';
  return (
    <div role="group" aria-label="Zoom" className="flex items-center gap-1">
      <Button
        type="button"
        variant="ghost"
        aria-label="Zoom out"
        title="Zoom out (Ctrl/⌘ −)"
        className={button}
        disabled={!canZoomOut}
        onClick={() => zoomBy(-1)}
      >
        <Minus aria-hidden="true" />
      </Button>
      <Button
        type="button"
        variant="ghost"
        aria-label={
          zoom
            ? `Zoom ${Math.round(zoom * 100)}%, reset to fit width`
            : 'Zoom: fit width'
        }
        title="Reset to fit width (Ctrl/⌘ 0)"
        className="h-8 min-h-8 min-w-14 px-2 tabular-nums"
        onClick={() => onZoomChange(0)}
      >
        {zoom ? `${Math.round(zoom * 100)}%` : 'Fit'}
      </Button>
      <Button
        type="button"
        variant="ghost"
        aria-label="Zoom in"
        title="Zoom in (Ctrl/⌘ +)"
        className={button}
        disabled={!canZoomIn}
        onClick={() => zoomBy(1)}
      >
        <Plus aria-hidden="true" />
      </Button>
      <Button
        type="button"
        variant="ghost"
        aria-label="Fit width"
        title="Fit width"
        className={button}
        disabled={zoom === 0}
        onClick={() => onZoomChange(0)}
      >
        <Maximize2 aria-hidden="true" />
      </Button>
    </div>
  );
}
