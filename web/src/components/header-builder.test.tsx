// @vitest-environment happy-dom
import { act, useState } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { BuiltHeader, FontFamily } from '@/api/assignment-styles';
import { HeaderBuilder } from './header-builder';
import { insertText, wrapSelection } from '@/lib/header-markup';

const row = {
  left: '',
  center: '',
  right: '',
  size: 11,
  layout: 'stacked',
  name_label: 'Name',
  id_label: 'Student ID',
  student_id: true,
} as const;
const start: BuiltHeader = {
  rows: [
    { ...row, kind: 'text', left: 'Course' },
    { ...row, kind: 'line' },
    { ...row, kind: 'name_id' },
  ],
  footer: { numbers: 'page_of', position: 'center', text: '' },
};

let latest: BuiltHeader;
let latestFont: FontFamily;
let root: Root;
let container: HTMLDivElement;

function Harness() {
  const [value, setValue] = useState(start);
  const [font, setFont] = useState<FontFamily>('serif');
  return (
    <HeaderBuilder
      value={value}
      font={font}
      onChange={(next) => {
        latest = next;
        setValue(next);
      }}
      onFontChange={(next) => {
        latestFont = next;
        setFont(next);
      }}
    />
  );
}

function byLabel(label: string) {
  return container.querySelector<HTMLElement>(`[aria-label="${label}"]`)!;
}
function button(text: string) {
  return [...container.querySelectorAll('button')].find(
    (item) => item.textContent?.trim() === text
  )!;
}
function choose(select: HTMLSelectElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLSelectElement.prototype,
    'value'
  )!.set!;
  setter.call(select, value);
  select.dispatchEvent(new Event('change', { bubbles: true }));
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  await act(async () => root.render(<Harness />));
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

it('adds rows, and offers a Name row only when there is none', async () => {
  expect(button('Name and ID')).toBeUndefined();
  await act(async () => button('Text').click());
  await act(async () => button('Space').click());
  expect(latest.rows.map((item) => item.kind)).toEqual([
    'text',
    'line',
    'name_id',
    'text',
    'space',
  ]);
});

it('moves and removes rows', async () => {
  await act(async () => byLabel('Move row 1 down').click());
  expect(latest.rows.map((item) => item.kind)).toEqual([
    'line',
    'text',
    'name_id',
  ]);
  await act(async () => byLabel('Move row 3 up').click());
  expect(latest.rows.map((item) => item.kind)).toEqual([
    'line',
    'name_id',
    'text',
  ]);
  await act(async () => byLabel('Remove row 2').click());
  expect(latest.rows.map((item) => item.kind)).toEqual(['line', 'text']);
  expect(button('Name and ID')).toBeDefined();
});

it('inserts a detail at the cursor and wraps a selection', async () => {
  const input = container.querySelector<HTMLInputElement>('#row-0-left')!;
  await act(async () => input.focus());
  input.setSelectionRange(6, 6);
  await act(async () =>
    choose(byLabel('Insert detail in row 1') as HTMLSelectElement, '{title}')
  );
  expect(latest.rows[0].left).toBe('Course{title}');
  input.setSelectionRange(0, 6);
  await act(async () => byLabel('Bold').click());
  expect(latest.rows[0].left).toBe('**Course**{title}');
});

it('changes the font, the footer and the Name row', async () => {
  await act(async () =>
    choose(
      container.querySelector<HTMLSelectElement>('select[id$="-font"]')!,
      'courier'
    )
  );
  expect(latestFont).toBe('courier');
  await act(async () =>
    choose(
      container.querySelector<HTMLSelectElement>('#row-2-layout')!,
      'side_by_side'
    )
  );
  expect(latest.rows[2].layout).toBe('side_by_side');
  await act(async () => byLabel('Student ID').click());
  expect(latest.rows[2].student_id).toBe(false);
  expect(container.textContent).toContain('put scanned pages in order');
});

it('wraps and inserts text', () => {
  expect(insertText('ab', 1, 1, '{date}').value).toBe('a{date}b');
  expect(wrapSelection('hello', 0, 5, 'color:red').value).toBe(
    '[hello]{color=red}'
  );
  expect(wrapSelection('x', 0, 1, 'underline').value).toBe('[x]{.underline}');
});
