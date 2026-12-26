// @vitest-environment happy-dom
/** Checks what Page setup says while closed, and when it closes itself. */
import { act, useRef, useState } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { assignmentStylesQuery } from '@/api/assignment-styles';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  PageSetup,
  pageSetupSummary,
  type PageSetupValues,
} from './page-setup';

const values: PageSetupValues = {
  date: '',
  time_limit: '',
  show_date: true,
  show_time_limit: true,
  name_position: 'center',
  cover_page: false,
  heading: '',
  subtitle: '',
  page_numbers: 'number',
  footer: '',
  heading_image: { src: '', alt: '', width: 40, draw: false },
  instructions_image: { src: '', alt: '', width: 40, place: 'below' },
  blank_pages: 0,
  formula_sheet: '',
};

const pressed = vi.fn();

/** Page setup with a field, a button and the side panel outside it. */
function Harness() {
  const [open, setOpen] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  return (
    <>
      <div ref={scroller} data-testid="scroller">
        <PageSetup
          values={values}
          disabled={false}
          open={open}
          onOpenChange={setOpen}
          sheetName=""
          onSheetName={() => {}}
          onChange={() => {}}
          onSeePages={() => {}}
          scrollElementRef={scroller}
        />
        <input aria-label="Question" />
        <button type="button" onClick={pressed}>
          Add question
        </button>
        <p>Some text</p>
      </div>
      <div id="assignment-side-panel">
        <button type="button">Zoom in</button>
      </div>
      <div role="separator" data-slot="resizable-handle" />
      <div role="dialog">
        <button type="button">In a popup</button>
      </div>
    </>
  );
}

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.useFakeTimers();
  pressed.mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  act(() => root.render(<Harness />));
  press(toggle());
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const find = <T extends Element = HTMLElement>(selector: string) =>
  container.querySelector<T>(selector)!;
const button = (name: string) =>
  [...container.querySelectorAll('button')].find(
    (element) => element.textContent?.trim() === name
  )!;
const toggle = () => find<HTMLButtonElement>('h3 button');
const isOpen = () => toggle().getAttribute('aria-expanded') === 'true';
const settle = () => act(() => vi.runAllTimers());

/** A whole mouse click, as a browser sends it. */
function press(element: Element) {
  act(() => {
    element.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    element.dispatchEvent(
      new MouseEvent('click', { bubbles: true, detail: 1 })
    );
  });
  settle();
}

it('closes on a click outside, after the click has done its work', () => {
  expect(isOpen()).toBe(true);
  const add = button('Add question');
  act(() => {
    add.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    add.focus();
  });
  settle();
  // Pressed but not yet released: nothing may move.
  expect(isOpen()).toBe(true);

  act(() => {
    add.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }));
  });
  expect(pressed).toHaveBeenCalledOnce();
  settle();
  expect(isOpen()).toBe(false);
});

it('closes on a click on plain text outside', () => {
  press(find('[data-testid="scroller"] > p'));
  expect(isOpen()).toBe(false);
});

it('closes when the focus moves to a field outside, not to a button', () => {
  act(() => find<HTMLInputElement>('[id$="-pages"]').focus());
  act(() => button('Add question').focus());
  settle();
  expect(isOpen()).toBe(true);

  act(() => find<HTMLInputElement>('[aria-label="Question"]').focus());
  settle();
  expect(isOpen()).toBe(false);
});

it('stays open for its own file window and switching windows', () => {
  const chooser = find<HTMLInputElement>(
    '[aria-label="Choose the formula sheet"]'
  );
  const opened = vi.fn();
  chooser.addEventListener('click', opened);
  press(button('Add a PDF…'));
  act(() => {
    window.dispatchEvent(new Event('blur'));
    window.dispatchEvent(new Event('focus'));
    chooser.dispatchEvent(new Event('cancel', { bubbles: true }));
  });
  settle();

  expect(opened).toHaveBeenCalled();
  expect(isOpen()).toBe(true);
});

it('stays open for the preview, its divider, popups and scrolling', () => {
  press(button('Zoom in'));
  press(find('[data-slot="resizable-handle"]'));
  press(button('In a popup'));
  act(() => {
    // Dragging a scrollbar or a touch scroll presses without a click.
    const scroller = find('[data-testid="scroller"]');
    scroller.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    scroller.dispatchEvent(new Event('scroll'));
    scroller.dispatchEvent(new Event('pointercancel', { bubbles: true }));
  });
  settle();
  expect(isOpen()).toBe(true);
});

it('stays open when a selection dragged from inside ends outside', () => {
  act(() => {
    find('[id$="-subtitle"]').dispatchEvent(
      new Event('pointerdown', { bubbles: true })
    );
    find('[data-testid="scroller"] > p').dispatchEvent(
      new MouseEvent('click', { bubbles: true, detail: 1 })
    );
  });
  settle();
  expect(isOpen()).toBe(true);
});

it('closes on Escape and returns the focus to its header', () => {
  const field = find<HTMLTextAreaElement>('[id$="-subtitle"]');
  act(() => field.focus());
  act(() => {
    field.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })
    );
  });

  expect(isOpen()).toBe(false);
  expect(document.activeElement).toBe(toggle());
});

it('opens and closes once from its header', () => {
  press(toggle());
  expect(isOpen()).toBe(false);
  press(toggle());
  expect(isOpen()).toBe(true);
});

it('scrolls so that what was pressed stays where it was', () => {
  const scroller = find<HTMLDivElement>('[data-testid="scroller"]');
  const add = button('Add question');
  scroller.scrollTop = 700;
  // The body is 500 pixels tall, so closing it lifts the button by that much.
  add.getBoundingClientRect = () => ({ top: isOpen() ? 600 : 100 }) as DOMRect;

  press(add);

  expect(scroller.scrollTop).toBe(200);
});

it('says what is set while closed', () => {
  expect(pageSetupSummary(values)).toBe('');
  expect(
    pageSetupSummary({
      ...values,
      subtitle: 'Chapter 1',
      page_numbers: 'page_of',
      footer: 'No calculators',
    })
  ).toBe('Subtitle · Numbers: Page 3 of 5 · Footer');
  expect(pageSetupSummary({ ...values, page_numbers: 'none' })).toBe(
    'No page numbers'
  );
  expect(
    pageSetupSummary({ ...values, name_position: 'right', cover_page: true })
  ).toBe('Name: top right · Cover page');
});

it('says that a style with its own header decides where the name goes', () => {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity } },
  });
  const area = { x: 0, y: 0, width: 1, height: 0.2 };
  client.setQueryData(assignmentStylesQuery.queryKey, [
    { id: 'mine', name: 'School', header: area, built_header: null },
  ] as never);
  const render = (styleId: string | null) =>
    act(() =>
      root.render(
        <QueryClientProvider client={client}>
          <PageSetup
            values={values}
            disabled={false}
            open
            onOpenChange={() => {}}
            sheetName=""
            onSheetName={() => {}}
            onChange={() => {}}
            styleId={styleId}
          />
        </QueryClientProvider>
      )
    );

  render('mine');
  expect(container.textContent).toContain('it decides where the name goes');
  render(null);
  expect(container.textContent).not.toContain('it decides where the name goes');
});
