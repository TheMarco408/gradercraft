// @vitest-environment happy-dom
import { act, useState } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useCanAssignGraders } from '@/hooks/use-can-assign-graders';
import { AssignGraders } from './assign-graders';
import { saveQuestionAssignments } from '@/api/question-assignments';

let auth: { enabled: boolean; role?: string };

vi.mock('@/api/auth', () => ({
  authQuery: { queryKey: ['auth'], queryFn: async () => auth },
}));
vi.mock('@/api/queries', () => ({
  answerFieldsQuery: () => ({
    queryKey: ['fields'],
    queryFn: async () => [
      { question_id: '1', label: '1', prompt: 'One?', points: 2 },
      { question_id: '2', label: '2', prompt: 'Two?', points: 3 },
    ],
  }),
}));
vi.mock('@/api/question-assignments', () => ({
  questionAssignmentsQuery: () => ({
    queryKey: ['qa'],
    queryFn: async () => ({
      assignments: { '1': 'ana@example.edu' },
      people: ['ana@example.edu', 'bo@example.edu'],
    }),
  }),
  saveQuestionAssignments: vi.fn(),
}));

/** Offers the panel only to those who may use it, as the Tools menu does. */
function Offer() {
  const [open, setOpen] = useState(false);
  return (
    <>
      {useCanAssignGraders() && (
        <button onClick={() => setOpen(true)}>Assign graders</button>
      )}
      <AssignGraders assignmentId="a" open={open} onOpenChange={setOpen} />
    </>
  );
}

let root: Root;
let container: HTMLDivElement;

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

async function render() {
  await act(async () =>
    root.render(
      <QueryClientProvider
        client={
          new QueryClient({ defaultOptions: { queries: { retry: false } } })
        }
      >
        <Offer />
      </QueryClientProvider>
    )
  );
  await settle();
}

const button = (label: string) =>
  [...document.body.querySelectorAll('button')].find(
    (item) => item.textContent === label
  );

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(saveQuestionAssignments).mockReset();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  document.body.innerHTML = '';
});

it('offers nothing to graders or when sign-in is off', async () => {
  auth = { enabled: false };
  await render();
  expect(button('Assign graders')).toBeUndefined();
  auth = { enabled: true, role: 'grader' };
  await render();
  expect(button('Assign graders')).toBeUndefined();
});

it('lets an instructor assign a question and saves every choice', async () => {
  auth = { enabled: true, role: 'instructor' };
  vi.mocked(saveQuestionAssignments).mockResolvedValue({
    assignments: {},
    people: [],
  });
  await render();
  await act(async () => button('Assign graders')!.click());
  await settle();

  const selects = [...document.body.querySelectorAll('select')];
  expect(selects.map((select) => select.value)).toEqual([
    'ana@example.edu',
    '',
  ]);
  await act(async () => {
    const select = selects[1];
    Object.getOwnPropertyDescriptor(
      HTMLSelectElement.prototype,
      'value'
    )!.set!.call(select, 'bo@example.edu');
    select.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await act(async () => button('Save')!.click());
  await settle();

  expect(saveQuestionAssignments).toHaveBeenCalledWith('a', {
    '1': 'ana@example.edu',
    '2': 'bo@example.edu',
  });
});
