// @vitest-environment happy-dom
/** Adding one student's paper: what the dialog asks for and what it sends. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { outlineQuery } from '@/api/outline';
import type { Submission } from '@/api/queries';
import type { Student } from '@/api/roster';
import { uploadScan } from '@/api/scans';
import { AddSubmissionDialog } from './add-submission-dialog';

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children: React.ReactNode }) => <a>{children}</a>,
}));
vi.mock('@/api/scans', async (original) => ({
  ...(await original<typeof import('@/api/scans')>()),
  uploadScan: vi.fn(),
}));

const ann = {
  id: 's1',
  sid: '7',
  first_name: 'Ann',
  last_name: 'Li',
} as Student;
const annsPaper = { id: 3, student_id: '7' } as Submission;

let root: Root;
let container: HTMLDivElement;
const onAdded = vi.fn();
const onOpenChange = vi.fn();

async function render({
  versions = [''],
  students = [ann],
  submissions = [] as Submission[],
} = {}) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: Infinity } },
  });
  client.setQueryData(outlineQuery('a').queryKey, {
    versions_with_regions: versions,
  } as never);
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <AddSubmissionDialog
          assignmentId="a"
          students={students}
          submissions={submissions}
          open
          onOpenChange={onOpenChange}
          onAdded={onAdded}
        />
      </QueryClientProvider>
    )
  );
}

const submit = () =>
  document.querySelector<HTMLButtonElement>('button[type="submit"]')!;

async function choose(name: string) {
  const input = document.querySelector<HTMLInputElement>(
    'input[aria-label="PDF file"]'
  )!;
  Object.defineProperty(input, 'files', {
    configurable: true,
    value: [new File(['%PDF'], name, { type: 'application/pdf' })],
  });
  await act(async () => {
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
}

async function pickStudent(name: string) {
  await act(async () =>
    document
      .querySelector<HTMLButtonElement>('button[aria-label^="Student:"]')!
      .click()
  );
  const option = [...document.querySelectorAll('[role="option"]')].find(
    (item) => item.textContent?.startsWith(name)
  ) as HTMLElement;
  await act(async () => option.click());
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(uploadScan).mockReset();
  onAdded.mockReset();
  onOpenChange.mockReset();
  container = document.body.appendChild(document.createElement('div'));
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = '';
});

it('sends a late paper to be read, when no student is chosen', async () => {
  await render();
  expect(submit().disabled).toBe(true);
  await choose('scan.pdf');
  expect(document.body.textContent).toContain('Read it from the paper');
  await act(async () =>
    document.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click()
  );
  await act(async () => submit().click());
  expect(uploadScan).toHaveBeenCalledWith(
    'a',
    expect.any(File),
    expect.any(Function),
    { sid: '', version: '', late: true, another: false }
  );
  expect(onAdded).toHaveBeenCalled();
  expect(onOpenChange).toHaveBeenCalledWith(false);
});

it('says when the student already has a submission, and adds only then', async () => {
  await render({ submissions: [annsPaper] });
  await choose('scan.pdf');
  await pickStudent('Ann Li');
  expect(document.body.textContent).toContain(
    'Ann Li already has a submission (#3). Adding this one keeps both.'
  );
  expect(submit().textContent).toContain('Add anyway');
  expect(uploadScan).not.toHaveBeenCalled();
  await act(async () => submit().click());
  expect(uploadScan).toHaveBeenCalledWith(
    'a',
    expect.any(File),
    expect.any(Function),
    { sid: '7', version: '', late: false, another: true }
  );
});

it('keeps the dialog open with the reason when sending fails', async () => {
  vi.mocked(uploadScan).mockRejectedValue(
    new Error('This PDF was already uploaded.')
  );
  await render({ students: [] });
  expect(document.querySelector('button[aria-label^="Student:"]')).toBeNull();
  await choose('notes.txt');
  expect(document.body.textContent).toContain('Choose a PDF file.');
  await choose('scan.pdf');
  await act(async () => submit().click());
  expect(document.body.textContent).toContain('This PDF was already uploaded.');
  expect(onOpenChange).not.toHaveBeenCalled();
});

it('asks for the version only when there are several', async () => {
  await render({ versions: ['A', 'B'] });
  await choose('scan.pdf');
  expect(document.querySelector('#add-submission-version')).not.toBeNull();
  expect(submit().disabled).toBe(true);
});

it('says to draw the outline first when there is none', async () => {
  await render({ versions: [] });
  await choose('scan.pdf');
  expect(document.body.textContent).toContain('Draw the outline first');
  expect(submit().disabled).toBe(true);
});
