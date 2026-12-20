// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { replaceTemplate } from '@/api/outline';
import type { ScanSetup } from '@/api/scan-setup';
import type { ScanBatch } from '@/api/scans';
import { ScanBatchCard } from './scan-batch';
import { ScanSplitSettings } from './scan-split-settings';

vi.mock('@tanstack/react-router', () => ({ Link: () => null }));
vi.mock('./scan-actions', () => ({ ScanActions: () => null }));

let versions: { version: string; template_pages: number | null }[];

vi.mock('@/api/scan-setup', () => ({
  scanSetupQuery: (id: string) => ({
    queryKey: ['assignments', id, 'scan-setup'],
    queryFn: async () => ({ versions }) as unknown as ScanSetup,
  }),
}));
vi.mock('@/api/outline', () => ({ replaceTemplate: vi.fn() }));

const batch = (over: Partial<ScanBatch> = {}) =>
  ({
    id: 'b1',
    filename: 'class.pdf',
    page_count: 39,
    created_at: '2026-12-12T10:00:00',
    status: 'uploaded',
    revision: 1,
    mode: 'fixed',
    pages_per_submission: null,
    groups: [],
    findings: [],
    excluded_pages: [],
    message: 'Choose how to separate this scan.',
    page_matches: {},
    ...over,
  }) as unknown as ScanBatch;

let root: Root;
let container: HTMLDivElement;

async function settle() {
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

let client: QueryClient;
async function show(node: React.ReactNode) {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>{node}</QueryClientProvider>
    )
  );
  await settle();
}

const addButton = () =>
  [...document.querySelectorAll('button')].find((item) =>
    item.textContent?.startsWith('Add the blank')
  );
const select = () => document.querySelector('[role="combobox"]');

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  versions = [{ version: '', template_pages: null }];
  vi.mocked(replaceTemplate).mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

it('without a blank PDF, says so, defaults to the same number of pages and offers to add it', async () => {
  await show(
    <ScanSplitSettings
      assignmentId="a1"
      batch={batch()}
      busy={false}
      submitLabel="Split"
      onSubmit={() => {}}
    />
  );
  expect(container.textContent).toContain('needs the blank assignment PDF');
  expect(select()?.textContent).toContain('Same number of pages each');
  expect(addButton()?.textContent).toBe('Add the blank assignment PDF…');
});

it('names the version that lacks its blank PDF', async () => {
  versions = [
    { version: 'A', template_pages: 4 },
    { version: 'B', template_pages: null },
  ];
  await show(
    <ScanSplitSettings
      assignmentId="a1"
      batch={batch()}
      busy={false}
      submitLabel="Split"
      onSubmit={() => {}}
    />
  );
  expect(addButton()?.textContent).toBe('Add the blank PDF for version B…');
});

it('with the blank PDF, chooses Where each paper starts and shows no button', async () => {
  versions = [{ version: '', template_pages: 4 }];
  await show(
    <ScanSplitSettings
      assignmentId="a1"
      batch={batch({ mode: 'printed' })}
      busy={false}
      submitLabel="Split"
      onSubmit={() => {}}
    />
  );
  expect(select()?.textContent).toContain('Where each paper starts');
  expect(addButton()).toBeUndefined();
});

it('uploads the blank PDF to the assignment, then enables and chooses Where each paper starts', async () => {
  vi.mocked(replaceTemplate).mockResolvedValue({} as never);
  await show(
    <ScanSplitSettings
      assignmentId="a1"
      batch={batch()}
      busy={false}
      submitLabel="Split"
      onSubmit={() => {}}
    />
  );
  versions = [{ version: '', template_pages: 4 }];
  const input = container.querySelector<HTMLInputElement>('input[type=file]')!;
  const file = new File(['%PDF'], 'blank.pdf', { type: 'application/pdf' });
  Object.defineProperty(input, 'files', { value: [file] });
  await act(async () => {
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await settle();
  expect(replaceTemplate).toHaveBeenCalledWith('a1', '', file);
  expect(addButton()).toBeUndefined();
  expect(select()?.textContent).toContain('Where each paper starts');
});

it('shows the reason a scan was sent back before it is split again', async () => {
  await show(
    <ScanBatchCard
      assignmentId="a1"
      batch={batch({
        message:
          'The pages could not be matched to the printed assignment. Splitting every 8 pages would give 4 papers of 8 pages and one of 7 pages.',
      })}
      versions={[]}
    />
  );
  expect(container.textContent).toContain('could not be matched');
  expect(container.textContent).toContain('4 papers of 8 pages and one of 7');
  expect(addButton()).toBeDefined();
});
