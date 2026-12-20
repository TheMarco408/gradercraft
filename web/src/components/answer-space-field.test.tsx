// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { AnswerSpaceField } from './answer-space-field';

let root: Root;
let container: HTMLDivElement;
const onChange = vi.fn();

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  onChange.mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

function type(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    'value'
  )!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
}
const radio = (value: string) =>
  container.querySelector<HTMLInputElement>(
    `input[type="radio"][value="${value}"]`
  );

it('typing a number of lines sets the space; out-of-range values wait', async () => {
  await act(async () =>
    root.render(
      <AnswerSpaceField
        kind="question"
        space={4}
        newPage={false}
        disabled={false}
        onChange={onChange}
      />
    )
  );
  const lines = container.querySelector<HTMLInputElement>(
    '[aria-label="Number of lines"]'
  )!;
  expect(lines.value).toBe('4');
  expect(radio('lines')!.checked).toBe(true);
  await act(async () => type(lines, '12'));
  expect(onChange).toHaveBeenLastCalledWith({ space: 12 });
  onChange.mockClear();
  await act(async () => type(lines, '0'));
  await act(async () => type(lines, '99'));
  expect(onChange).not.toHaveBeenCalled();
});

it('Share the space left removes the size', async () => {
  await act(async () =>
    root.render(
      <AnswerSpaceField
        kind="question"
        space={4}
        newPage={false}
        disabled={false}
        onChange={onChange}
      />
    )
  );
  await act(async () => radio('auto')!.click());
  expect(onChange).toHaveBeenLastCalledWith({ space: 'auto' });
});

it('a question with parts only chooses its page', async () => {
  await act(async () =>
    root.render(
      <AnswerSpaceField
        kind="parent"
        space={null}
        newPage={true}
        disabled={false}
        onChange={onChange}
      />
    )
  );
  expect(radio('lines')).toBeNull();
  const box = container.querySelector<HTMLInputElement>(
    'input[type="checkbox"]'
  )!;
  expect(box.checked).toBe(true);
  await act(async () => box.click());
  expect(onChange).toHaveBeenLastCalledWith({ new_page: false });
});

it('stays as printed on a scanned assignment: disabled, with the reason', async () => {
  const { LayoutLock, LAYOUT_LOCKED } = await import('@/lib/layout-lock');
  await act(async () =>
    root.render(
      <LayoutLock.Provider value={LAYOUT_LOCKED}>
        <AnswerSpaceField
          kind="question"
          space={4}
          newPage={false}
          disabled={false}
          onChange={onChange}
        />
      </LayoutLock.Provider>
    )
  );
  expect(container.querySelector('fieldset')!.disabled).toBe(true);
  expect(
    container.querySelector<HTMLInputElement>('input[type="checkbox"]')!
      .disabled
  ).toBe(true);
  expect(container.textContent).toContain('Stays as printed');
  expect(radio('lines')!.checked).toBe(true);
});
