// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ReactNode } from 'react';
import { ReadAnswers } from './read-answers';
import {
  planReadAnswers,
  startReadAnswers,
  type ReadJob,
  type ReadPlan,
} from '@/api/read-answers';

vi.mock('@/api/read-answers', () => ({
  readingActive: (job: ReadJob | null) =>
    job?.status === 'starting' || job?.status === 'running',
  readAnswersJobQuery: (id: string) => ({
    queryKey: ['assignments', id, 'read-answers'],
    queryFn: async () => null,
  }),
  planReadAnswers: vi.fn(),
  startReadAnswers: vi.fn(),
  cancelReadAnswers: vi.fn(),
  dismissReadAnswers: vi.fn(),
}));
const handwriting = vi.hoisted(() => ({
  available: true,
  kind: 'cloud',
  reason: 'Set up AI to read and grade handwriting',
}));
vi.mock('@/lib/handwriting-ai', () => ({
  useHandwritingAi: () => handwriting,
}));
vi.mock('./ui/alert-dialog', () => {
  const Box = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  return {
    AlertDialog: ({
      open,
      children,
    }: {
      open: boolean;
      children: ReactNode;
    }) => (open ? <div role="dialog">{children}</div> : null),
    AlertDialogContent: Box,
    AlertDialogHeader: Box,
    AlertDialogTitle: Box,
    AlertDialogDescription: Box,
    AlertDialogFooter: Box,
    AlertDialogCancel: Box,
    AlertDialogAction: ({
      children,
      disabled,
      onClick,
    }: {
      children: ReactNode;
      disabled?: boolean;
      onClick: () => void;
    }) => (
      <button data-action disabled={disabled} onClick={onClick}>
        {children}
      </button>
    ),
  };
});

const plan: ReadPlan = {
  unread: 3,
  students: 2,
  tesseract_problem: null,
  ai_provider: 'Local AI',
  ai_problem: null,
  handwriting_ai: true,
  confirm: null,
};

let root: Root;
let container: HTMLDivElement;
let client: QueryClient;

async function settle() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

function button(text: string) {
  return [...container.querySelectorAll('button')].find((item) =>
    item.textContent?.includes(text)
  )!;
}

async function click(element: HTMLElement) {
  await act(async () => element.click());
  await settle();
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(planReadAnswers).mockReset();
  vi.mocked(startReadAnswers).mockReset();
  vi.mocked(startReadAnswers).mockResolvedValue({
    status: 'starting',
    reader: 'ai',
    message: '',
    total: 0,
    done: 0,
    read: 0,
    unreadable: 0,
    skipped: 0,
  });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <ReadAnswers assignmentId="a1" />
      </QueryClientProvider>
    )
  );
  await settle();
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  client.clear();
  vi.unstubAllGlobals();
});

it('reads with the built-in AI and offers no Tesseract choice', async () => {
  vi.mocked(planReadAnswers).mockResolvedValue(plan);
  await click(button('Read answers'));
  expect(container.textContent).toContain(
    '3 answers from 2 students have no text yet'
  );
  expect(container.textContent).not.toContain('Tesseract');
  expect(container.querySelector('input[type=radio]')).toBeNull();
  const assistant = [...container.querySelectorAll('a')].find((item) =>
    item.getAttribute('href')?.endsWith('/assignments/a1/assistant')
  );
  expect(assistant?.textContent).toBe('Ask your AI assistant');
  await click(container.querySelector<HTMLButtonElement>('[data-action]')!);
  expect(startReadAnswers).toHaveBeenCalledWith('a1', 'ai', false);
  expect(container.textContent).toContain('Starting the AI');
});

it('asks before sending to a cloud', async () => {
  vi.mocked(planReadAnswers).mockResolvedValue({
    ...plan,
    ai_provider: 'Cloud AI',
    confirm: '3 answer images will be sent to ai.example.',
  });
  await click(button('Read answers'));
  expect(container.textContent).toContain('will be sent to ai.example');
  const action = container.querySelector<HTMLButtonElement>('[data-action]')!;
  expect(action.textContent).toBe('Send and read');
  await click(action);
  expect(startReadAnswers).toHaveBeenCalledWith('a1', 'ai', true);
});

it('says so when every answer already has text', async () => {
  vi.mocked(planReadAnswers).mockResolvedValue({ ...plan, unread: 0 });
  await click(button('Read answers'));
  expect(container.querySelector('[role=dialog]')).toBeNull();
  expect(container.textContent).toContain('Every answer already has text.');
});

it('links to Setup when the AI is not ready, and cannot start', async () => {
  vi.mocked(planReadAnswers).mockResolvedValue({
    ...plan,
    ai_provider: null,
    ai_problem: 'The AI isn’t set up.',
    handwriting_ai: false,
  });
  await click(button('Read answers'));
  const link = [...container.querySelectorAll('a')].find(
    (item) => item.textContent === 'Open Setup'
  );
  expect(link?.getAttribute('href')).toMatch(/\/setup$/);
  expect(
    container.querySelector<HTMLButtonElement>('[data-action]')!.disabled
  ).toBe(true);
});

it('shows the reason, not the button, when no AI may read handwriting', async () => {
  handwriting.available = false;
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <ReadAnswers assignmentId="a1" />
      </QueryClientProvider>
    )
  );
  await settle();
  expect(container.textContent).toContain(
    'Set up AI to read and grade handwriting'
  );
  expect(container.textContent).toContain('Ask your AI assistant');
  expect(
    [...container.querySelectorAll('button')].some((item) =>
      item.textContent?.includes('Read answers')
    )
  ).toBe(false);
  handwriting.available = true;
});
