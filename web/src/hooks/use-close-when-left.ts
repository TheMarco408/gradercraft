/**
 * Closes a fold-out section of a long form when the person moves on: a click or
 * tap outside it, or the focus moving to a field outside it. Closing makes
 * everything below move up, so it waits until the click is complete and then
 * scrolls, keeping what was pressed or focused where it was on screen.
 */
import { useEffect, useLayoutEffect, useRef, type RefObject } from 'react';
import { flushSync } from 'react-dom';
import { sidePanelId } from '@/components/assignment-panes';

/** Controls a person types or chooses in. */
const FIELDS =
  'input, textarea, select, [contenteditable="true"], [role="textbox"], [role="combobox"]';

/** Places outside the section that still belong to working on it: the preview
 * beside the editor, the line that resizes it, and popups, which are drawn at
 * the end of the page rather than inside what opened them. */
const STAYS_OPEN = [
  `#${sidePanelId}`,
  '[data-slot="resizable-handle"]',
  '[role="dialog"]',
  '[role="alertdialog"]',
  '[role="menu"]',
  '[role="listbox"]',
  '[data-base-ui-portal]',
].join(',');

export function useCloseWhenLeft({
  open,
  ref,
  scrollElementRef,
  onClose,
}: {
  open: boolean;
  /** The whole section, its own header included. */
  ref: RefObject<HTMLElement | null>;
  /** The box the form scrolls in. */
  scrollElementRef?: RefObject<HTMLElement | null>;
  onClose: () => void;
}) {
  // The newest callback, so that the listeners are not added again on every
  // render.
  const close = useRef(onClose);
  useLayoutEffect(() => {
    close.current = onClose;
  });

  useEffect(() => {
    if (!open) return;
    let timer: number | undefined;
    // A press moves the focus before its click is complete; the click decides.
    let pressing = false;
    let pressedInside = false;
    // Coming back to the window focuses the same element again, which is not
    // the focus moving.
    let focused = document.activeElement;

    const inside = (target: Element) => !!ref.current?.contains(target);
    const elsewhere = (target: EventTarget | null): target is Element =>
      target instanceof Element &&
      !inside(target) &&
      !target.closest(STAYS_OPEN);

    /** Close, keeping `target` at the same height on screen. */
    function closeKeeping(target: Element) {
      // The click may replace what was pressed, so what holds it is remembered.
      const chain: Element[] = [];
      for (let node: Element | null = target; node; node = node.parentElement)
        chain.push(node);
      window.clearTimeout(timer);
      // After the event, so that the click lands before anything moves.
      timer = window.setTimeout(() => {
        const scroller = scrollElementRef?.current ?? document.documentElement;
        const anchor = chain.find(
          (node) =>
            node.isConnected && node !== scroller && scroller.contains(node)
        );
        const before = anchor?.getBoundingClientRect().top;
        // The browser's own scroll anchoring would correct the same move twice.
        const anchoring = scroller.style.overflowAnchor;
        scroller.style.overflowAnchor = 'none';
        flushSync(() => close.current());
        if (anchor && before !== undefined)
          scroller.scrollTop += anchor.getBoundingClientRect().top - before;
        scroller.style.overflowAnchor = anchoring;
      });
    }

    function pointerDown(event: Event) {
      pressing = true;
      pressedInside = event.target instanceof Element && inside(event.target);
    }
    function pressEnded() {
      pressing = false;
    }
    function click(event: MouseEvent) {
      // A drag that starts inside, such as selecting text, may end outside.
      const dragged = pressedInside && event.detail > 0;
      pressing = false;
      pressedInside = false;
      // A click without a pointer (`detail` 0) while the focus is inside is
      // the form's own doing, such as Enter submitting it.
      const fromInside =
        event.detail === 0 &&
        !!document.activeElement &&
        inside(document.activeElement);
      if (!dragged && !fromInside && elsewhere(event.target))
        closeKeeping(event.target);
    }
    function focusIn(event: FocusEvent) {
      const target = event.target;
      const moved = target !== focused;
      focused = target instanceof Element ? target : null;
      if (moved && !pressing && elsewhere(target) && target.matches(FIELDS))
        closeKeeping(target);
    }

    // Capture: before the pressed control can remove itself or stop the event.
    const events = [
      ['pointerdown', pointerDown],
      ['pointercancel', pressEnded],
      ['keydown', pressEnded],
      ['click', click],
      ['focusin', focusIn],
    ] as [string, EventListener][];
    for (const [name, listener] of events)
      document.addEventListener(name, listener, true);
    return () => {
      window.clearTimeout(timer);
      for (const [name, listener] of events)
        document.removeEventListener(name, listener, true);
    };
  }, [open, ref, scrollElementRef]);
}
