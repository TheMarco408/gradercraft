// @vitest-environment happy-dom
import { act, useRef, useState } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { ZoomControl, stepZoom } from './zoom-control';

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

function Harness() {
  const [zoom, setZoom] = useState(0);
  const target = useRef<HTMLDivElement>(null);
  return (
    <div>
      <ZoomControl
        zoom={zoom}
        scale={zoom || 0.8}
        onZoomChange={setZoom}
        keysTarget={target}
      />
      <div ref={target} tabIndex={0} id="page">
        page
      </div>
    </div>
  );
}

let host: HTMLDivElement;
let root: Root;
beforeEach(() => {
  host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  act(() => root.render(<Harness />));
});
afterEach(() => {
  act(() => root.unmount());
  host.remove();
});

const percent = () =>
  host.querySelector<HTMLButtonElement>('[title^="Reset to fit width"]')!;
const button = (name: string) =>
  host.querySelector<HTMLButtonElement>(`[aria-label="${name}"]`)!;
const click = (element: HTMLElement) =>
  act(() => {
    element.click();
  });
const dispatch = (element: Element, event: Event) => {
  act(() => {
    element.dispatchEvent(event);
  });
  return event;
};
const wheelEvent = (ctrlKey: boolean) => {
  const event = new Event('wheel', { cancelable: true, bubbles: true });
  Object.assign(event, { deltaY: -100, ctrlKey });
  return event;
};
const key = (init: KeyboardEventInit) =>
  new KeyboardEvent('keydown', { cancelable: true, bubbles: true, ...init });

it('steps from the fitted scale and resets', () => {
  expect(percent().textContent).toBe('Fit');
  click(button('Zoom in'));
  expect(percent().textContent).toBe('90%');
  click(button('Zoom out'));
  expect(percent().textContent).toBe('75%');
  click(percent());
  expect(percent().textContent).toBe('Fit');
  click(button('Zoom in'));
  click(button('Fit width'));
  expect(percent().textContent).toBe('Fit');
});

it('handles keys and the wheel only inside the page view', () => {
  const page = host.querySelector<HTMLElement>('#page')!;
  const outside = dispatch(document.body, key({ key: '=', ctrlKey: true }));
  expect(outside.defaultPrevented).toBe(false);
  expect(percent().textContent).toBe('Fit');

  page.focus();
  const inside = dispatch(page, key({ key: '=', ctrlKey: true }));
  expect(inside.defaultPrevented).toBe(true);
  expect(percent().textContent).toBe('90%');

  const wheel = dispatch(page, wheelEvent(true));
  expect(wheel.defaultPrevented).toBe(true);
  expect(percent().textContent).toBe('100%');
  const plain = dispatch(page, wheelEvent(false));
  expect(plain.defaultPrevented).toBe(false);
  expect(percent().textContent).toBe('100%');

  dispatch(page, key({ key: '0', metaKey: true }));
  expect(percent().textContent).toBe('Fit');
});

it('picks the nearest step', () => {
  expect(stepZoom(0.8, 1)).toBe(0.9);
  expect(stepZoom(0.8, -1)).toBe(0.75);
  expect(stepZoom(3, 1)).toBe(3);
});
