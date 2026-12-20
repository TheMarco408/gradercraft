// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { OutlineRow } from './outline-editor';
import type { Row } from '@/lib/outline-draft';

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children?: unknown }) => <a>{children as string}</a>,
  useBlocker: vi.fn(),
}));

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  (
    globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
  ).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

function row(id: string | null): Row {
  const leaf = { key: 'k1', id, title: 'Limits', points: 3, boxes: [] };
  return {
    key: 'k1',
    label: '1',
    question: { ...leaf, parts: [] },
    leaf,
  } as Row;
}

function show(item: Row, editing: 'all' | 'boxes' | 'none' = 'all') {
  act(() =>
    root.render(
      <ol>
        <OutlineRow
          row={item}
          active={false}
          armed={false}
          editing={editing}
          inputRef={() => {}}
          onActivate={() => {}}
          onChange={() => {}}
          onArm={() => {}}
          onPlace={() => {}}
        />
      </ol>
    )
  );
}

it('shows a saved question name and points as plain text', () => {
  show(row('q1'));
  expect(container.querySelector('input')).toBeNull();
  expect(container.textContent).toContain('Limits');
  expect(
    container.querySelector('[aria-label="Question 1 points"]')?.textContent
  ).toBe('3');
});

it('lets only a question added here be named, with no points field', () => {
  show(row(null));
  const input = container.querySelector('input')!;
  expect(input.getAttribute('aria-label')).toBe('Question 1 title');
  expect(container.querySelectorAll('input')).toHaveLength(1);
});

it('offers no delete, move or subquestion action', () => {
  show(row('q1'));
  expect(container.textContent).not.toMatch(/Delete|Move up|subquestion/);
});
