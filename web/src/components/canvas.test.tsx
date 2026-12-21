// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ReactElement, ReactNode } from 'react';
import { CanvasExport } from './canvas-export';
import { CanvasImport } from './canvas-import';
import {
  fillGradebook,
  gradebookColumns,
  startCanvasPost,
  type CanvasImportJob,
} from '@/api/canvas';

const state = vi.hoisted(() => ({
  importJob: null as CanvasImportJob | null,
  aiUnconfirmed: 0,
}));

vi.mock('@/api/hand-back', () => ({
  handBackCheckQuery: (id: string) => ({
    queryKey: ['assignments', id, 'hand-back-check'],
    queryFn: async () => ({
      ready: true,
      papers: 0,
      graded_answers: 0,
      total_answers: 0,
      problems: [],
    }),
  }),
}));

vi.mock('@/api/canvas', () => {
  const active = (job: { status: string } | null | undefined) =>
    ['starting', 'running', 'cancelling'].includes(job?.status ?? '');
  return {
    canvasJobActive: active,
    canvasStatusQuery: {
      queryKey: ['canvas'],
      queryFn: async () => ({
        base_url: 'https://school.instructure.com',
        token_saved: true,
        can_configure: true,
      }),
    },
    canvasCoursesQuery: {
      queryKey: ['canvas', 'courses'],
      queryFn: async () => [
        { id: 7, name: 'Data Structures', course_code: 'CS146' },
      ],
    },
    canvasAssignmentsQuery: (id: number) => ({
      queryKey: ['canvas', 'courses', id, 'assignments'],
      queryFn: async () => [{ id: 70, name: 'Quiz 1', points_possible: 10 }],
    }),
    canvasGradesQuery: (id: string, partial: boolean) => ({
      queryKey: ['assignments', id, 'canvas', 'grades', partial],
      queryFn: async () => ({
        ready: 1,
        curved: false,
        ai_unconfirmed: state.aiUnconfirmed,
        grades: [
          {
            submission_id: 1,
            student_id: '1',
            student_name: 'Ada',
            total: 8,
            raw_total: 8,
            possible: 10,
            status: 'ready',
            reason: '',
          },
          {
            submission_id: 2,
            student_id: '2',
            student_name: 'Alan',
            total: 0,
            raw_total: 0,
            possible: 10,
            status: 'ungraded',
            reason: '1 question(s) not graded yet.',
          },
        ],
      }),
    }),
    canvasPostJobQuery: (id: string) => ({
      queryKey: ['assignments', id, 'canvas', 'post'],
      queryFn: async () => null,
    }),
    canvasImportJobQuery: (id: string) => ({
      queryKey: ['assignments', id, 'canvas', 'import'],
      queryFn: async () => state.importJob,
    }),
    gradebookColumns: vi.fn(),
    fillGradebook: vi.fn(),
    startCanvasPost: vi.fn(),
    cancelCanvasPost: vi.fn(),
    connectCanvas: vi.fn(),
    disconnectCanvas: vi.fn(),
    startCanvasImport: vi.fn(),
    dismissCanvasImport: vi.fn(),
  };
});
vi.mock('./ui/sheet', () => {
  const Box = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  return {
    Sheet: ({ open, children }: { open: boolean; children: ReactNode }) =>
      open ? <div role="dialog">{children}</div> : null,
    SheetContent: Box,
    SheetHeader: Box,
    SheetTitle: Box,
    SheetDescription: Box,
  };
});
vi.mock('./ui/tabs', () => {
  const Box = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  return { Tabs: Box, TabsList: Box, TabsTrigger: Box, TabsContent: Box };
});

let root: Root;
let container: HTMLDivElement;
let client: QueryClient;

async function settle() {
  for (let i = 0; i < 3; i++)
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

async function choose(select: HTMLSelectElement, value: string) {
  await act(async () => {
    select.value = value;
    select.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await settle();
}

async function render(element: ReactElement) {
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>{element}</QueryClientProvider>
    )
  );
  await settle();
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(gradebookColumns).mockReset();
  vi.mocked(fillGradebook).mockReset();
  vi.mocked(startCanvasPost).mockReset();
  state.importJob = null;
  state.aiUnconfirmed = 0;
  URL.createObjectURL = vi.fn(() => 'blob:x');
  URL.revokeObjectURL = vi.fn();
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  client.clear();
  vi.unstubAllGlobals();
});

it('fills the matching gradebook column', async () => {
  vi.mocked(gradebookColumns).mockResolvedValue([
    { heading: 'Quiz 1 (101)', title: 'Quiz 1', canvas_id: '101' },
  ]);
  vi.mocked(fillGradebook).mockResolvedValue({
    csv: 'x',
    filename: 'Canvas gradebook - Quiz 1 (101).csv',
    column: 'Quiz 1 (101)',
    created: false,
    filled: 1,
    without_grade: 1,
    not_in_gradebook: [],
    zero_matched: ['paper 123, gradebook 00123'],
  });
  await render(<CanvasExport assignmentId="a1" title="Quiz 1" />);
  await click(button('Canvas'));
  expect(container.textContent).toContain('1 of 2 papers ready for Canvas');

  const input = container.querySelector<HTMLInputElement>(
    '#canvas-gradebook-file'
  )!;
  const file = new File(['Student,SIS User ID\n'], 'export.csv', {
    type: 'text/csv',
  });
  Object.defineProperty(input, 'files', { value: [file] });
  await act(async () =>
    input.dispatchEvent(new Event('change', { bubbles: true }))
  );
  await settle();
  const column = container.querySelector<HTMLSelectElement>(
    '#canvas-gradebook-column'
  )!;
  expect(column.value).toBe('Quiz 1 (101)');

  await click(button('Download filled gradebook'));
  expect(fillGradebook).toHaveBeenCalledWith(
    'a1',
    'Student,SIS User ID\n',
    'Quiz 1 (101)',
    false
  );
  expect(container.textContent).toContain('1 score in Quiz 1 (101)');
  expect(container.textContent).toContain('ignoring leading zeros');
  expect(container.textContent).toContain('paper 123, gradebook 00123');
});

it('asks before sending grades to Canvas', async () => {
  vi.mocked(startCanvasPost).mockResolvedValue({
    status: 'starting',
    message: '',
    total: 0,
    done: 0,
    posted: 0,
    not_ready: 0,
    skipped_unchanged: 0,
    failures: [],
  });
  await render(<CanvasExport assignmentId="a1" title="Quiz 1" />);
  await click(button('Canvas'));
  await choose(container.querySelector('#canvas-course')!, '7');
  await choose(container.querySelector('#canvas-assignment')!, '70');
  await click(button('Send 1 grade…'));
  expect(container.textContent).toContain(
    'to “Quiz 1” in Data Structures on school.instructure.com'
  );
  expect(container.textContent).toContain(
    'rubric items and score for each question, plus feedback a person wrote or approved'
  );
  expect(container.textContent).toContain(
    'Not included: AI analysis, the AI tag'
  );
  expect(container.textContent).not.toContain('AI scores nobody confirmed');
  expect(startCanvasPost).not.toHaveBeenCalled();
  await click(button('Send to Canvas'));
  expect(startCanvasPost).toHaveBeenCalledWith('a1', {
    course_id: 7,
    assignment_id: 70,
    partial: false,
    attach_feedback: false,
    confirm_send: true,
    grades_only: false,
    resend_unchanged: false,
  });
  expect(container.textContent).toContain('Connecting to Canvas');
});

it('says how many papers are held back for AI scores nobody confirmed', async () => {
  state.aiUnconfirmed = 3;
  await render(<CanvasExport assignmentId="a1" title="Quiz 1" />);
  await click(button('Canvas'));
  await choose(container.querySelector('#canvas-course')!, '7');
  await choose(container.querySelector('#canvas-assignment')!, '70');
  await click(button('Send 1 grade…'));
  expect(container.textContent).toContain(
    '3 papers have AI scores nobody confirmed; they are not sent.'
  );
});

it('can send grades only, without comments', async () => {
  vi.mocked(startCanvasPost).mockResolvedValue({
    status: 'starting',
    message: '',
    total: 0,
    done: 0,
    posted: 0,
    not_ready: 0,
    skipped_unchanged: 0,
    failures: [],
  });
  await render(<CanvasExport assignmentId="a1" title="Quiz 1" />);
  await click(button('Canvas'));
  await choose(container.querySelector('#canvas-course')!, '7');
  await choose(container.querySelector('#canvas-assignment')!, '70');
  const label = [...container.querySelectorAll('label')].find((item) =>
    item.textContent?.startsWith('Grades only')
  )!;
  await click(label);
  await click(button('Send 1 grade…'));
  expect(container.textContent).toContain('only, with no comments');
  expect(container.textContent).not.toContain('Not included');
  await click(button('Send to Canvas'));
  expect(startCanvasPost).toHaveBeenCalledWith(
    'a1',
    expect.objectContaining({ grades_only: true, attach_feedback: false })
  );
});

it('reports an import, with the students that need attention', async () => {
  state.importJob = {
    status: 'done',
    message: '2 student PDF(s).',
    skipped_files: ['notes.docx: not a PDF or photo'],
    students: [
      {
        canvas_name: 'lovelaceada',
        student_name: 'Ada Lovelace',
        late: true,
        outcome: 'queued',
        reason: '',
      },
      {
        canvas_name: 'babbagecharles',
        student_name: null,
        late: false,
        outcome: 'unmatched',
        reason: 'Not matched to the roster.',
      },
    ],
  };
  await render(<CanvasImport assignmentId="a1" versions={[]} />);
  expect(container.textContent).toContain(
    'Canvas: 1 student added · 1 to match on the Submissions page · 1 file not usable'
  );
  await click(button('Details'));
  expect(container.textContent).toContain(
    'babbagecharles: Not matched to the roster.'
  );
  expect(container.textContent).toContain('Ada Lovelace: late in Canvas');
});
