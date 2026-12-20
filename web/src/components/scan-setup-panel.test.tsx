// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { updateScanSetup, type ScanSetup } from '@/api/scan-setup';
import { ScanSetupSummary } from './scan-setup-panel';

let setup: ScanSetup;
let auth: { enabled: boolean; admin: boolean };

vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => auth },
}));
vi.mock('@/api/course-checks', () => ({
  courseChecksQuery: {
    queryKey: ['course-checks'],
    queryFn: async () => ({
      answer_areas: 'ask',
      check_answer_areas: 'ask',
      check_splits: 'always',
    }),
  },
  updateCourseChecks: vi.fn(),
}));
vi.mock('@/api/scan-setup', () => ({
  scanSetupQuery: (id: string) => ({
    queryKey: ['assignments', id, 'scan-setup'],
    queryFn: async () => setup,
  }),
  updateScanSetup: vi.fn(),
}));

let root: Root;
let container: HTMLDivElement;

async function settle() {
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

async function render() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <ScanSetupSummary assignmentId="a1" />
      </QueryClientProvider>
    )
  );
  await settle();
}

const summary = () =>
  document.querySelector('[aria-label="How scans split"]')?.textContent;
const button = (text: string) =>
  [...document.querySelectorAll('button')].find(
    (item) => item.textContent === text
  );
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
  auth = { enabled: false, admin: false };
  setup = {
    versions: [
      {
        version: '',
        template_pages: 2,
        generated: false,
        pages_per_student: null,
        pages: 2,
      },
    ],
    split_automatically: true,
    check_splits: null,
    course_check_splits: 'always',
    pages: 2,
    reason: '',
  };
  vi.mocked(updateScanSetup).mockReset();
  vi.mocked(updateScanSetup).mockImplementation(
    async (_id, patch) =>
      ({
        ...setup,
        ...patch,
      }) as ScanSetup
  );
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('sums up how scans split', async () => {
  await render();
  expect(summary()).toBe(
    'Prints on 2 pages per student · New scans split on their own · Check each split'
  );
});

it('says why new scans wait', async () => {
  setup = {
    ...setup,
    versions: [
      { ...setup.versions[0], version: 'A' },
      { ...setup.versions[0], version: 'B', template_pages: 3, pages: 3 },
    ],
    pages: null,
    reason:
      'The versions print on different numbers of pages (version A: 2 pages, version B: 3 pages).',
  };
  await render();
  expect(summary()).toContain('New scans wait for you to split them');
  expect(summary()).toContain('different numbers of pages');
});

it('only an instructor opens the settings', async () => {
  auth = { enabled: true, admin: false };
  await render();
  expect(button('Scanning settings')).toBeUndefined();
});

it('saves pages per student, splitting and checks for this assignment', async () => {
  auth = { enabled: true, admin: true };
  await render();
  await act(async () => button('Scanning settings')!.click());
  await settle();
  const pages = document.querySelector<HTMLInputElement>(
    'input[type="number"]'
  )!;
  expect(pages.value).toBe('2');
  await act(async () => type(pages, '3'));
  const skip = document.querySelector<HTMLInputElement>(
    'input[type="radio"][value="skip_when_clean"]'
  )!;
  await act(async () => skip.click());
  await act(async () => button('Save')!.click());
  await settle();
  expect(updateScanSetup).toHaveBeenCalledWith('a1', {
    split_automatically: true,
    check_splits: 'skip_when_clean',
    pages_per_student: { '': 3 },
  });
  expect(summary()).toContain('Skip the check when nothing looks wrong');
});

it('refuses a bad number without saving', async () => {
  auth = { enabled: false, admin: false };
  await render();
  await act(async () => button('Scanning settings')!.click());
  await settle();
  const pages = document.querySelector<HTMLInputElement>(
    'input[type="number"]'
  )!;
  await act(async () => type(pages, '0'));
  await act(async () => button('Save')!.click());
  await settle();
  expect(updateScanSetup).not.toHaveBeenCalled();
  // The browser's own check on the number field stops the form first.
  expect(pages.validity.valid).toBe(false);
});

it('a generated template shows its exact count and no field', async () => {
  setup = {
    ...setup,
    versions: [{ ...setup.versions[0], generated: true }],
  };
  await render();
  await act(async () => button('Scanning settings')!.click());
  await settle();
  expect(document.querySelector('input[type="number"]')).toBeNull();
  expect(document.body.textContent).toContain(
    'GraderCraft made this template, so the count is exact.'
  );
  await act(async () => button('Save')!.click());
  await settle();
  expect(updateScanSetup).toHaveBeenCalledWith('a1', {
    split_automatically: true,
    check_splits: null,
  });
});
