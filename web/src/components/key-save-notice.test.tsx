// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { updateAssignment } from '@/api/queries';
import { useKeySaves } from '@/stores/key-saves';
import { KeySaveNotice } from './key-save-notice';

vi.mock('@/api/queries', () => ({ updateAssignment: vi.fn(async () => ({})) }));

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  (
    globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
  ).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  useKeySaves.setState({ last: null, undone: 0 });
  vi.mocked(updateAssignment).mockClear();
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

function show(assignmentId = 'a1') {
  act(() =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <KeySaveNotice assignmentId={assignmentId} />
      </QueryClientProvider>
    )
  );
}

it('shows nothing until a save re-scored grades of this assignment', () => {
  show();
  expect(container.textContent).toBe('');
  act(() =>
    useKeySaves
      .getState()
      .record({ assignmentId: 'other', regraded: 2, before: 'a', after: 'b' })
  );
  expect(container.textContent).toBe('');
});

it('says how many grades were re-scored and Undo saves the previous key back', async () => {
  show();
  act(() =>
    useKeySaves
      .getState()
      .record({ assignmentId: 'a1', regraded: 3, before: 'old', after: 'new' })
  );
  expect(container.textContent).toContain('Re-scored 3 graded answers');
  const undo = [...container.querySelectorAll('button')].find(
    (button) => button.textContent === 'Undo'
  )!;
  await act(async () => undo.click());
  expect(updateAssignment).toHaveBeenCalledWith('a1', 'old', 'new', {
    remember: false,
  });
  expect(useKeySaves.getState()).toMatchObject({ last: null, undone: 1 });
  expect(container.textContent).toBe('');
});
