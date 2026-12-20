// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { QAPreview } from '@/api/queries';
import { balanceDraftPoints } from '@/api/course-points';
import { PointsTotalBar } from './points-total-bar';

type Question = QAPreview['document']['questions'][number];

vi.mock('@/api/course-points', () => ({ balanceDraftPoints: vi.fn() }));

const questions = [
  { id: 'q1', source_line: 1, prompt: 'A', points: 2, answers: [], rubric: [] },
  { id: 'q2', source_line: 4, prompt: 'B', points: 3, answers: [], rubric: [] },
] as unknown as Question[];

let root: Root;
let container: HTMLDivElement;
let onApply: ReturnType<
  typeof vi.fn<(result: unknown, target: number) => void>
>;
let onUndo: ReturnType<typeof vi.fn<() => void>>;

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

async function render(canUndo = false) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <PointsTotalBar
          questions={questions}
          versionLabel=""
          usualTotal={100}
          disabled={false}
          canUndo={canUndo}
          onApply={onApply}
          onUndo={onUndo}
        />
      </QueryClientProvider>
    )
  );
  await settle();
}

function button(name: string) {
  return [...document.querySelectorAll('button')].find(
    (item) => item.textContent?.trim() === name
  )!;
}

function type(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    'value'
  )!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  onApply = vi.fn<(result: unknown, target: number) => void>();
  onUndo = vi.fn<() => void>();
  vi.mocked(balanceDraftPoints).mockReset();
  vi.mocked(balanceDraftPoints).mockResolvedValue({
    questions: [
      { points: 40, parts: [] },
      { points: 60, parts: [] },
    ],
  });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('shows the total and balances to the usual total', async () => {
  await render();
  expect(container.textContent).toContain('Total: 5 points');
  await act(async () => button('Balance points').click());
  await settle();
  expect(balanceDraftPoints).toHaveBeenCalledWith(
    {
      questions: [
        { points: 2, parts: [], pinned: false },
        { points: 3, parts: [], pinned: false },
      ],
      target: 100,
      mode: 'proportional',
    },
    expect.anything()
  );
  expect(document.body.textContent).toContain('40');
  await act(async () => button('Apply').click());
  expect(onApply).toHaveBeenCalledWith(
    {
      questions: [
        { points: 40, parts: [] },
        { points: 60, parts: [] },
      ],
    },
    100
  );
});

it('sends pins and the chosen mode, and refuses a quarter-point total', async () => {
  await render();
  await act(async () => button('Balance points').click());
  await settle();
  const pin = document.querySelector<HTMLElement>(
    '[aria-label="Keep the points of question 1"]'
  )!;
  await act(async () => pin.click());
  const even = document.querySelector<HTMLInputElement>('input[value="even"]')!;
  await act(async () => even.click());
  await settle();
  expect(vi.mocked(balanceDraftPoints).mock.lastCall![0]).toMatchObject({
    mode: 'even',
    questions: [{ pinned: true }, { pinned: false }],
  });

  const total = document.querySelector<HTMLInputElement>(
    'input[type="number"]'
  )!;
  const calls = vi.mocked(balanceDraftPoints).mock.calls.length;
  await act(async () => type(total, '10.25'));
  await settle();
  expect(vi.mocked(balanceDraftPoints).mock.calls.length).toBe(calls);
  expect(document.body.textContent).toContain('whole or half points');
  expect(button('Apply').disabled).toBe(true);
});

it('offers undo after a balance', async () => {
  await render(true);
  await act(async () => button('Undo balance').click());
  expect(onUndo).toHaveBeenCalled();
});
