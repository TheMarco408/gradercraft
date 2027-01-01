// @vitest-environment happy-dom
/**
 * Tests of the Mark answers window: what is sent when boxes are drawn, and
 * that closing does not lose them silently.
 */
import { act, useState, type ComponentProps } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import * as api from '@/api/paper-boxes';
import { OwnPaperNotice, PaperBoxesDialog } from './paper-boxes';

vi.mock('@/api/paper-boxes', async (original) => ({
  ...(await original<typeof api>()),
  paperBoxesQuery: () => ({
    queryKey: ['assignments', 'a', 'submissions', 1, 'boxes'],
    queryFn: async () => stored,
  }),
  savePaperBoxes: vi.fn(async () => stored),
}));

// The drawing itself needs a browser: here a button draws one fixed box.
vi.mock('./outline-template', () => ({
  OutlineTemplate: ({ onDraw }: { onDraw: (box: object) => void }) => (
    <button
      onClick={() =>
        onDraw({ page: 1, x: 0.1, y: 0.2, width: 0.5, height: 0.1 })
      }
    >
      draw
    </button>
  ),
}));

const stored: api.PaperBoxes = {
  revision: 'r1',
  unchecked: true,
  own_paper: true,
  no_name: false,
  name_box: null,
  id_box: null,
  questions: [
    { question_id: 'q1', boxes: [] },
    { question_id: 'q2a', boxes: [] },
  ],
};
const region = { page: 1, bbox: [0.1, 0.2, 0.5, 0.1] };

/** Opens the window from a button, as the Tools menu on Grade does. */
function MarkAnswers(paper: ComponentProps<typeof OwnPaperNotice>) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button onClick={() => setOpen(true)}>Mark answers</button>
      <PaperBoxesDialog {...paper} open={open} onOpenChange={setOpen} />
    </>
  );
}

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  (
    globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
  ).IS_REACT_ACT_ENVIRONMENT = true;
  vi.mocked(api.savePaperBoxes).mockClear();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

async function show(notice = false) {
  const Part = notice ? OwnPaperNotice : MarkAnswers;
  await act(async () =>
    root.render(
      <QueryClientProvider client={new QueryClient()}>
        <Part assignmentId="a" submissionId={1} questionId="q2a" />
      </QueryClientProvider>
    )
  );
}

/** Press the button whose text or label starts with `name`. */
async function press(name: string) {
  const button = [...document.querySelectorAll('button')].find((item) =>
    (item.getAttribute('aria-label') ?? item.textContent ?? '').startsWith(name)
  );
  if (!button) throw new Error(`No button ${name}`);
  await act(async () => button.click());
  await act(async () => new Promise((done) => setTimeout(done, 20)));
}

const sent = () => vi.mocked(api.savePaperBoxes).mock.calls[0]?.[2];

it('sends the boxes drawn for the open question and for the name', async () => {
  await show();
  await press('Mark answers');
  await press('draw');
  await press('draw');
  await press('Name');
  await press('draw');
  await press('Save and return');
  expect(sent()).toEqual({
    revision: 'r1',
    own_paper: true,
    no_name: false,
    name_box: region,
    id_box: null,
    questions: [{ question_id: 'q2a', boxes: [region, region] }],
  });
  expect(document.querySelector('[role="dialog"]')).toBeNull();
});

it('asks before drawn boxes are lost', async () => {
  await show();
  await press('Mark answers');
  await press('draw');
  await press('Close');
  expect(document.body.textContent).toContain('Close without saving');
  await press('Keep editing');
  await press('Close');
  await press('Discard changes');
  expect(document.querySelector('[role="dialog"]')).toBeNull();
  expect(api.savePaperBoxes).not.toHaveBeenCalled();
});

it('answers the notice without opening the window', async () => {
  await show(true);
  await press('Show whole pages');
  expect(sent()).toMatchObject({ own_paper: true, questions: [] });
  vi.mocked(api.savePaperBoxes).mockClear();
  await press('It is the printed assignment');
  expect(sent()).toMatchObject({ own_paper: false, questions: [] });
});
