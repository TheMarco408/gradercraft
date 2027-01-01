/**
 * The Outline page's "Full height" button. It flips the flag the page and the
 * page shell read, lets Escape turn it off again, and turns it off when the
 * button leaves the screen, so no page is ever left without its heading.
 */
import { useEffect } from 'react';
import { Maximize2, Minimize2 } from 'lucide-react';
import { cn } from 'cn';
import {
  setOutlineFullHeight,
  useOutlineFullHeight,
} from '@/stores/outline-full-height';
import { Button } from './ui/button';

/** Open menus, dialogs and lists, which close on Escape themselves. */
const OVERLAYS =
  '[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]';

/** Fields a person types or chooses in, where Escape belongs to the field. */
const FIELDS =
  'input:not([type="range"], [type="checkbox"]), textarea, select, [contenteditable="true"]';

export function FullHeightButton({
  labelClassName,
}: {
  /** Lets a narrow header keep the text for screen readers only. */
  labelClassName?: string;
}) {
  const fullHeight = useOutlineFullHeight((state) => state.fullHeight);

  useEffect(() => () => setOutlineFullHeight(false), []);

  useEffect(() => {
    if (!fullHeight) return;
    // Noted on the way down, before a menu or dialog closes itself: once it has
    // closed there is no telling that the key was meant for it.
    let overlayOpen = false;
    const look = () => {
      overlayOpen = document.querySelector(OVERLAYS) !== null;
    };
    const leave = (event: KeyboardEvent) => {
      const { target } = event;
      if (
        event.key !== 'Escape' ||
        // A box on the template marks the key as used.
        event.defaultPrevented ||
        event.isComposing ||
        overlayOpen ||
        (target instanceof Element && target.closest(FIELDS))
      )
        return;
      setOutlineFullHeight(false);
    };
    window.addEventListener('keydown', look, true);
    window.addEventListener('keydown', leave);
    return () => {
      window.removeEventListener('keydown', look, true);
      window.removeEventListener('keydown', leave);
    };
  }, [fullHeight]);

  const label = fullHeight ? 'Exit full height' : 'Full height';
  const Icon = fullHeight ? Minimize2 : Maximize2;
  return (
    <Button
      type="button"
      // Filled while on, so it reads as pressed.
      variant={fullHeight ? 'default' : 'outline'}
      size="sm"
      className="shrink-0"
      title={fullHeight ? 'Exit full height (Esc)' : 'Full height'}
      onClick={() => setOutlineFullHeight(!fullHeight)}
    >
      <Icon aria-hidden="true" />
      <span className={cn(labelClassName)}>{label}</span>
    </Button>
  );
}
