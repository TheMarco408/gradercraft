/** The start-up page's steps: they play by default and can be paused. */
// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { HowItWorks } from './how-it-works';

let root: Root;
let container: HTMLDivElement;

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  // Every media query matches, "prefers-reduced-motion: reduce" included.
  vi.stubGlobal('matchMedia', () => ({
    matches: true,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
  vi.useFakeTimers({
    toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'],
  });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  await act(async () => root.render(<HowItWorks />));
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const selected = () =>
  container.querySelector('[role=tab][aria-selected=true]')?.textContent;

it('plays by default, also on a computer set to reduce motion', async () => {
  expect(selected()).toContain('Outline the template');
  await act(async () => vi.advanceTimersByTime(6500));
  expect(selected()).toContain('Upload scans');
});

it('stays on a step once paused', async () => {
  const pause = container.querySelector<HTMLButtonElement>(
    '[aria-label="Pause steps"]'
  )!;
  await act(async () => pause.click());
  await act(async () => vi.advanceTimersByTime(20_000));
  expect(selected()).toContain('Outline the template');
  expect(container.querySelector('[aria-label="Play steps"]')).not.toBeNull();
});
