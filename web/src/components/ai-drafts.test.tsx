// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useAiDrafts } from '@/hooks/use-ai-drafts';
import { AiDraftActions, AiDraftStatus } from './ai-drafts';

const handwriting = vi.hoisted(() => ({
  available: true,
  kind: 'cloud',
  reason: 'Set up AI to read and grade handwriting',
}));
vi.mock('@/lib/handwriting-ai', () => ({
  useHandwritingAi: () => handwriting,
}));
vi.mock('@/api/queries', () => ({
  aiDraftJobQuery: (id: string) => ({
    queryKey: ['assignments', id, 'ai-drafts'],
    queryFn: async () => null,
  }),
  planAiDrafts: vi.fn(),
  startAiDrafts: vi.fn(),
  cancelAiDrafts: vi.fn(),
  dismissAiDrafts: vi.fn(),
}));

/** Both parts, which share their state on the Grade page too. */
function Drafting() {
  const drafting = useAiDrafts('a1');
  return (
    <>
      <AiDraftStatus drafting={drafting} />
      <AiDraftActions
        assignmentId="a1"
        drafting={drafting}
        onStart={() => {}}
      />
    </>
  );
}

let root: Root;
let container: HTMLDivElement;
let client: QueryClient;

async function show() {
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <Drafting />
      </QueryClientProvider>
    )
  );
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
});
afterEach(async () => {
  handwriting.available = true;
  await act(async () => root.unmount());
  container.remove();
  client.clear();
  vi.unstubAllGlobals();
});

const links = () => [...container.querySelectorAll('a')];

it('offers the assistant first, then the built-in AI button', async () => {
  await show();
  expect(links()[0]?.textContent).toBe('Ask your AI assistant');
  expect(links()[0]?.getAttribute('href')).toMatch(
    /\/assignments\/a1\/assistant$/
  );
  expect(container.querySelector('button')?.textContent).toBe(
    'Draft grades with built-in AI'
  );
});

it('hides the button and says why when no AI may grade handwriting', async () => {
  handwriting.available = false;
  await show();
  expect(container.querySelector('button')).toBeNull();
  expect(container.textContent).toContain(
    'Set up AI to read and grade handwriting'
  );
  expect(links().map((item) => item.textContent)).toEqual([
    'Open Setup',
    'Ask your AI assistant',
  ]);
});
