// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { normalizeHotkey } from '@tanstack/react-hotkeys';
import { usePreferences } from '@/stores/preferences';
import { gradingActions, shortcutError } from '@/lib/grading-shortcuts';
import { useGradingHotkeys } from './use-grading-hotkeys';

let root: Root;
let container: HTMLDivElement;
const rubric1 = vi.fn();
const rubricNext1 = vi.fn();
const rubricNext10 = vi.fn();
const showShortcuts = vi.fn();

function Screen() {
  useGradingHotkeys(
    [
      { action: 'rubric1', callback: rubric1 },
      { action: 'rubricNext1', callback: rubricNext1 },
      { action: 'rubricNext10', callback: rubricNext10 },
      { action: 'showShortcuts', callback: showShortcuts },
    ],
    { ignoreInputs: true, requireReset: true }
  );
  return <textarea aria-label="Feedback" />;
}

/** A key event as a browser makes it. happy-dom says AltGraph whenever Alt
 * is down; a browser says so only for the AltGr key. */
function keyEvent(type: string, key: string, options: KeyboardEventInit) {
  const event = new KeyboardEvent(type, {
    key,
    bubbles: true,
    cancelable: true,
    ...options,
  });
  Object.defineProperty(event, 'getModifierState', {
    value: (name: string) =>
      ({
        Alt: !!options.altKey,
        Control: !!options.ctrlKey,
        Meta: !!options.metaKey,
        Shift: !!options.shiftKey,
      })[name] ?? false,
  });
  return event;
}

async function press(key: string, options: KeyboardEventInit = {}) {
  const event = keyEvent('keydown', key, options);
  await act(async () => document.activeElement?.dispatchEvent(event));
  await act(async () =>
    document.activeElement?.dispatchEvent(keyEvent('keyup', key, options))
  );
  return event;
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  for (const mock of [rubric1, rubricNext1, rubricNext10, showShortcuts])
    mock.mockClear();
  usePreferences.setState({ gradingBindings: {}, gradingShortcuts: true });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  await act(async () => root.render(<Screen />));
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

it('Alt+number finishes the answer while typing feedback; a plain number is typed', async () => {
  container.querySelector('textarea')!.focus();

  const typed = await press('1', { code: 'Digit1' });
  expect(typed.defaultPrevented).toBe(false);
  expect(rubric1).not.toHaveBeenCalled();

  // Option+1 on a Mac types "¡": the key's position still counts.
  const finished = await press('¡', { code: 'Digit1', altKey: true });
  expect(finished.defaultPrevented).toBe(true);
  expect(rubricNext1).toHaveBeenCalledTimes(1);

  await press('º', { code: 'Digit0', altKey: true });
  expect(rubricNext10).toHaveBeenCalledTimes(1);
});

it('Alt+number also works outside a text box, and plain numbers still choose', async () => {
  (document.activeElement as HTMLElement | null)?.blur();
  await press('1', { code: 'Digit1' });
  await press('1', { code: 'Digit1', altKey: true });
  expect(rubric1).toHaveBeenCalledTimes(1);
  expect(rubricNext1).toHaveBeenCalledTimes(1);
});

it.each(['MacIntel', 'Win32', 'Linux x86_64'])(
  'the default Alt+number keys are accepted and conflict with nothing on %s',
  (platform) => {
    vi.stubGlobal('navigator', { platform, userAgent: '' });
    for (const n of [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] as const) {
      const action = `rubricNext${n}` as const;
      expect(
        shortcutError(action, gradingActions[action].key, {})
      ).toBeUndefined();
    }
  }
);

it.each([
  ['US', 'Slash'],
  ['German (Shift+ß)', 'Minus'],
  ['French (Shift+,)', 'KeyM'],
])('? shows the shortcuts on a %s layout', async (_layout, code) => {
  (document.activeElement as HTMLElement | null)?.blur();
  await press('?', { code, shiftKey: true });
  expect(showShortcuts).toHaveBeenCalledTimes(1);
});

it('a saved Shift+/ for the shortcuts still works on a US layout', async () => {
  await act(async () =>
    usePreferences.setState({
      // Typed as a string: the library's types no longer accept this spelling,
      // but a binding saved by an earlier version can still hold it.
      gradingBindings: { showShortcuts: normalizeHotkey('Shift+/') },
    })
  );
  (document.activeElement as HTMLElement | null)?.blur();
  await press('?', { code: 'Slash', shiftKey: true });
  expect(showShortcuts).toHaveBeenCalledTimes(1);
});
