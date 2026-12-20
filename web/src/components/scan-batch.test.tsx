// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ScanBatch } from '@/api/scans';
import { ScanBatchCard } from './scan-batch';

vi.mock('@tanstack/react-router', () => ({ Link: () => null }));
vi.mock('@/api/scan-setup', () => ({
  scanSetupQuery: (id: string) => ({
    queryKey: ['assignments', id, 'scan-setup'],
    queryFn: async () => ({ versions: [] }),
  }),
}));
vi.mock('./scan-actions', () => ({ ScanActions: () => null }));
vi.mock('./scan-review', () => ({ ScanReview: () => <p>review body</p> }));

function batch(status: ScanBatch['status']) {
  return {
    id: 'b1',
    filename: 'class.pdf',
    page_count: 2,
    created_at: '2026-12-12T10:00:00',
    status,
    revision: 1,
    groups: [],
    findings: [],
    excluded_pages: [],
    message: '',
    page_matches: {},
  } as unknown as ScanBatch;
}

let root: Root;
let container: HTMLDivElement;
const client = new QueryClient();

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

function render(status: ScanBatch['status']) {
  act(() =>
    root.render(
      <QueryClientProvider client={client}>
        <ScanBatchCard assignmentId="a1" batch={batch(status)} versions={[]} />
      </QueryClientProvider>
    )
  );
}

function expanded() {
  return (
    container
      .querySelector('[aria-expanded]')
      ?.getAttribute('aria-expanded') === 'true'
  );
}

it.each([
  ['uploaded', true],
  ['review', true],
  ['failed', true],
  ['checking', false],
  ['ready', false],
  ['removed', false],
] as const)('a %s scan starts open: %s', (status, open) => {
  render(status);
  expect(expanded()).toBe(open);
});

it('opens itself when a split comes to need review, and closes once submissions are created', () => {
  render('checking');
  expect(expanded()).toBe(false);
  render('review');
  expect(expanded()).toBe(true);
  render('queued');
  expect(expanded()).toBe(true);
  render('ready');
  expect(expanded()).toBe(false);
});
