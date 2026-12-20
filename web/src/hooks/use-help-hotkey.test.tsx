// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useHelpHotkey } from './use-help-hotkey';

const navigate = vi.fn();
const route = vi.hoisted(() => ({ current: '/assignments' }));
vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => navigate,
  useMatchRoute:
    () =>
    ({ to }: { to: string }) =>
      to === route.current,
}));

let root: Root;
let container: HTMLDivElement;

function Screen() {
  useHelpHotkey();
  return <input aria-label="Title" />;
}

async function render(path: string) {
  route.current = path;
  await act(async () => root.render(<Screen />));
}

async function press(code: string) {
  // Cancelable, as a browser's key events are: the old hook lost every press
  // to the library's own preventDefault.
  const init = {
    key: '?',
    code,
    shiftKey: true,
    bubbles: true,
    cancelable: true,
  };
  await act(async () => {
    document.body.dispatchEvent(new KeyboardEvent('keydown', init));
    document.body.dispatchEvent(new KeyboardEvent('keyup', init));
  });
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  navigate.mockClear();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

it.each([
  ['US', 'Slash'],
  ['German (Shift+ß)', 'Minus'],
  ['French (Shift+,)', 'KeyM'],
])('? opens Help on a %s layout', async (_layout, code) => {
  await render('/assignments');
  await press(code);
  expect(navigate).toHaveBeenCalledWith({ to: '/help' });
});

it('? is left alone on the Grade page and while typing', async () => {
  await render('/assignments/$assignmentId/grade');
  await press('Slash');
  expect(navigate).not.toHaveBeenCalled();

  await render('/assignments');
  const field = container.querySelector('input')!;
  field.focus();
  await act(async () => {
    field.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: '?',
        code: 'Slash',
        shiftKey: true,
        bubbles: true,
      })
    );
  });
  expect(navigate).not.toHaveBeenCalled();
});
