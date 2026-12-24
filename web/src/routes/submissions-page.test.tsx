// @vitest-environment happy-dom
/** What a grader may do with a paper's student, against an instructor. */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { submissionsQuery, type Submission } from '@/api/queries';
import { setStudent } from '@/api/roster';
import { suggestStudent } from '@/api/student-suggestions';
import SubmissionsPage from './submissions-page';

const paper = (id: number, name: string) =>
  ({
    id,
    student_name: name,
    student_id: name && '7',
    version: null,
    match_percent: null,
    read_from_page: false,
    candidates: [],
    question_scores: {},
    name_image_url: null,
    id_image_url: null,
  }) as unknown as Submission;
const papers = [paper(1, 'Ann Li'), paper(2, '')];

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children: React.ReactNode }) => <a>{children}</a>,
}));
vi.mock('@/router', () => ({
  submissionsRoute: {
    useLoaderData: () => ({
      assignment: { id: 'a' },
      submissions: papers,
      students: null,
    }),
    useSearch: () => ({}),
  },
}));
vi.mock('@/components/read-answers', () => ({ ReadAnswers: () => null }));
vi.mock('@/components/remove-submission-dialog', () => ({
  RemoveSubmissionDialog: () => null,
}));
vi.mock('@/components/student-suggestions', () => ({
  StudentSuggestions: () => <p>Waiting for an instructor</p>,
}));
vi.mock('@/api/roster', async (original) => ({
  ...(await original<typeof import('@/api/roster')>()),
  setStudent: vi.fn(),
}));
vi.mock('@/api/student-suggestions', () => ({
  studentSuggestionsQuery: () => ({
    queryKey: ['suggestions'],
    queryFn: async () => [],
  }),
  suggestStudent: vi.fn(),
}));

let root: Root;
let container: HTMLDivElement;

async function render(role: 'grader' | 'instructor') {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: Infinity } },
  });
  client.setQueryData(['auth'], { enabled: true, role });
  client.setQueryData(submissionsQuery('a').queryKey, papers);
  client.setQueryData(['assignments', 'a', 'removed-submissions'], []);
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <SubmissionsPage />
      </QueryClientProvider>
    )
  );
}

/** Open the student form of a paper. */
async function open(id: number) {
  await act(async () =>
    document
      .querySelector<HTMLButtonElement>(
        `button[aria-label^="Student for submission ${id}"]`
      )!
      .click()
  );
}

async function type(selector: string, text: string) {
  await act(async () => {
    const field = document.querySelector<
      HTMLInputElement | HTMLTextAreaElement
    >(selector)!;
    const kind =
      field instanceof HTMLTextAreaElement
        ? HTMLTextAreaElement
        : HTMLInputElement;
    Object.getOwnPropertyDescriptor(kind.prototype, 'value')!.set!.call(
      field,
      text
    );
    field.dispatchEvent(new Event('input', { bubbles: true }));
  });
}

const button = (label: string) =>
  [...document.querySelectorAll('button')].find(
    (item) => item.textContent === label
  );

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(setStudent).mockReset();
  vi.mocked(suggestStudent).mockReset();
  container = document.body.appendChild(document.createElement('div'));
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.innerHTML = '';
});

it('lets a grader only suggest another student, with a reason', async () => {
  await render('grader');
  expect(container.textContent).not.toContain('Waiting for an instructor');
  await open(1);
  await type('#suggest-student-1-name', 'Bo Diaz');
  await type('#suggest-student-1-sid', '9');
  expect(button('Suggest')!.disabled).toBe(true);
  await type('#suggest-student-1-reason', 'The name is on page 2.');
  await act(async () => button('Suggest')!.click());
  expect(suggestStudent).toHaveBeenCalledWith('a', 1, {
    student_name: 'Bo Diaz',
    student_id: '9',
    reason: 'The name is on page 2.',
  });
  expect(setStudent).not.toHaveBeenCalled();
});

it('lets a grader name a paper that has no student', async () => {
  vi.mocked(setStudent).mockResolvedValue(paper(2, 'Bo Diaz'));
  await render('grader');
  await open(2);
  await type('#student-name-2', 'Bo Diaz');
  await act(async () => button('Save')!.click());
  expect(setStudent).toHaveBeenCalledWith('a', 2, {
    student_name: 'Bo Diaz',
    student_id: '',
  });
});

it('lets an instructor change the student and see suggestions', async () => {
  vi.mocked(setStudent).mockResolvedValue(paper(1, 'Bo Diaz'));
  await render('instructor');
  expect(container.textContent).toContain('Waiting for an instructor');
  await open(1);
  await type('#student-name-1', 'Bo Diaz');
  await act(async () => button('Save')!.click());
  expect(setStudent).toHaveBeenCalled();
});
