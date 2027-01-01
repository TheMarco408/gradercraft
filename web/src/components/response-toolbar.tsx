/**
 * The controls in the toolbar over the student response on the Grade page
 * that the answer's picture and the full paper have in common.
 */
import { ExternalLink, ZoomIn, ZoomOut } from 'lucide-react';
import { useGradingShortcutHints } from '@/hooks/use-grading-hotkeys';
import type { GradingAction } from '@/lib/grading-shortcuts';
import { Button } from './ui/button';

/** Zoom out, back to fit, and zoom in. A missing `onZoomOut` or `onZoomIn`
 * means that end is reached, and turns its button off. */
export function ZoomTools({
  percent,
  onZoomOut,
  onFit,
  onZoomIn,
}: {
  /** The zoom shown now, in percent. */
  percent: number;
  onZoomOut: (() => void) | undefined;
  onFit: () => void;
  onZoomIn: (() => void) | undefined;
}) {
  const { shortcut, shortcutAria } = useGradingShortcutHints();
  const hint = (label: string, action: GradingAction) =>
    shortcut(action) ? `${label} (${shortcut(action)})` : label;
  return (
    <div className="flex items-center gap-2">
      <Button
        variant="ghost"
        size="icon"
        aria-label="Zoom out"
        title={hint('Zoom out', 'zoomOut')}
        aria-keyshortcuts={shortcutAria('zoomOut')}
        disabled={!onZoomOut}
        onClick={onZoomOut}
      >
        <ZoomOut />
      </Button>
      <Button
        variant="ghost"
        onClick={onFit}
        title={hint('Fit image', 'fitImage')}
        aria-keyshortcuts={shortcutAria('fitImage')}
      >
        {percent}% · Fit
      </Button>
      <Button
        variant="ghost"
        size="icon"
        aria-label="Zoom in"
        title={hint('Zoom in', 'zoomIn')}
        aria-keyshortcuts={shortcutAria('zoomIn')}
        disabled={!onZoomIn}
        onClick={onZoomIn}
      >
        <ZoomIn />
      </Button>
    </div>
  );
}

/** Opens what is shown, the picture or the PDF, in a browser tab of its own.
 * Always last in the toolbar, whichever part of the view was drawn first. */
export function OpenInNewTab({ href }: { href: string }) {
  return (
    <a
      className="order-last ms-auto flex min-h-10 items-center gap-2 px-2 text-sm hover:underline hover:underline-offset-4"
      href={href}
      target="_blank"
      rel="noreferrer"
    >
      Open in new tab <ExternalLink size={14} aria-hidden="true" />
    </a>
  );
}
