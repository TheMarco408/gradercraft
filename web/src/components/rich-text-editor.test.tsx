// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { RichTextEditor } from './rich-text-editor';

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

const field = () => container.querySelector<HTMLElement>('[role="textbox"]')!;

async function show(props: Partial<Parameters<typeof RichTextEditor>[0]> = {}) {
  const onChange = vi.fn();
  await act(async () =>
    root.render(
      <RichTextEditor value="" onChange={onChange} label="Text" {...props} />
    )
  );
  return onChange;
}

it('shows the markup as formatted text', async () => {
  await show({ value: 'Say **hi** to [you]{.underline color=blue}.' });
  expect(field().querySelector('strong')?.textContent).toBe('hi');
  expect(field().querySelector('u')?.textContent).toBe('you');
  expect(field().querySelector('[data-color="blue"]')).not.toBeNull();
});

it('writes only the markup, whatever the browser put in the page', async () => {
  const onChange = await show();
  await act(async () => {
    field().innerHTML = 'a <b>b</b>&nbsp;<i>c</i> <div>d</div>';
    field().dispatchEvent(new Event('input', { bubbles: true }));
  });
  expect(onChange).toHaveBeenLastCalledWith('a **b** *c* d');
});

it('has the toolbar and the color menu', async () => {
  const onAddPicture = vi.fn();
  await show({ onAddPicture });
  const names = [...container.querySelectorAll('button')].map(
    (item) => item.getAttribute('aria-label') ?? item.textContent
  );
  expect(names).toEqual(
    expect.arrayContaining([
      'Bold',
      'Italic',
      'Underline',
      'Text color',
      'Add picture',
    ])
  );
  await act(async () =>
    container.querySelector<HTMLElement>('[aria-label="Text color"]')!.click()
  );
  for (const color of [
    'black',
    'gray',
    'red',
    'blue',
    'green',
    'purple',
    'orange',
  ])
    expect(
      container.querySelector(`[aria-label="Color ${color}"]`)
    ).not.toBeNull();
  await act(async () =>
    container.querySelector<HTMLElement>('button:not([aria-label])')!.click()
  );
  expect(onAddPicture).toHaveBeenCalled();
});

it('Ctrl+B, Escape and Enter', async () => {
  const onCancel = vi.fn();
  const onSubmit = vi.fn();
  await show({ onCancel, onSubmit });
  const exec = vi.fn(() => true);
  document.execCommand = exec;
  const press = (init: KeyboardEventInit) => {
    const event = new KeyboardEvent('keydown', {
      bubbles: true,
      cancelable: true,
      ...init,
    });
    field().dispatchEvent(event);
    return event;
  };
  await act(async () => void press({ key: 'b', ctrlKey: true }));
  expect(exec).toHaveBeenCalledWith('bold');
  await act(async () => void press({ key: 'i', metaKey: true }));
  expect(exec).toHaveBeenCalledWith('italic');
  expect(press({ key: 'Enter' }).defaultPrevented).toBe(true);
  expect(onSubmit).not.toHaveBeenCalled();
  press({ key: 'Enter', ctrlKey: true });
  expect(onSubmit).toHaveBeenCalled();
  press({ key: 'Escape' });
  expect(onCancel).toHaveBeenCalled();
});

it('pastes plain text only', async () => {
  const onChange = await show();
  document.execCommand = vi.fn(() => false);
  field().focus();
  const range = document.createRange();
  range.selectNodeContents(field());
  window.getSelection()!.removeAllRanges();
  window.getSelection()!.addRange(range);
  const event = new Event('paste', { bubbles: true, cancelable: true });
  Object.assign(event, {
    clipboardData: {
      getData: (type: string) =>
        type === 'text/plain' ? 'one\ntwo' : '<b>no</b>',
    },
  });
  await act(async () => void field().dispatchEvent(event));
  expect(event.defaultPrevented).toBe(true);
  expect(onChange).toHaveBeenLastCalledWith('one two');
});
