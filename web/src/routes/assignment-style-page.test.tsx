// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  EditAssignmentStylePage,
  NewAssignmentStylePage,
} from './assignment-style-page';
import {
  createAssignmentStyle,
  previewAssignmentStyle,
  updateAssignmentStyle,
  type AssignmentStyle,
  type BuiltHeader,
} from '@/api/assignment-styles';

const navigate = vi.fn();
let styles: AssignmentStyle[] = [];
const row = {
  left: '',
  center: '',
  right: '',
  size: 11,
  layout: 'stacked',
  name_label: 'Name',
  id_label: 'Student ID',
  student_id: true,
} as const;
const starter: BuiltHeader = {
  rows: [
    { ...row, kind: 'text', left: 'Course name' },
    { ...row, kind: 'name_id' },
  ],
  footer: { numbers: 'page_of', position: 'center', text: '' },
};

vi.mock('@tanstack/react-router', () => ({
  Link: (props: { children: unknown }) => <a>{props.children as never}</a>,
  useRouter: () => ({ navigate }),
}));
vi.mock('@/router', () => ({
  editAssignmentStyleRoute: { useParams: () => ({ styleId: 'lined' }) },
}));
vi.mock('@/components/assignment-style-marker', () => ({
  AssignmentStyleMarker: () => <div data-testid="marker" />,
}));
vi.mock('@/components/assignment-pdf-viewer', () => ({
  default: () => <div data-testid="pdf" />,
}));
vi.mock('@/api/assignment-styles', () => ({
  assignmentStylesQuery: {
    queryKey: ['assignment-styles'],
    queryFn: async () => styles,
  },
  createAssignmentStyle: vi.fn(async () => ({ id: 'new' })),
  updateAssignmentStyle: vi.fn(async () => ({ id: 'lined' })),
  previewAssignmentStyle: vi.fn(async () => new Blob(['%PDF'])),
  starterHeaderQuery: {
    queryKey: ['starter'],
    queryFn: async () => starter,
  },
  uploadStylePage: vi.fn(),
  stylePageUrl: (url: string) => url,
}));

let root: Root;
let container: HTMLDivElement;
let client: QueryClient;

async function settle() {
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

async function render(page: React.ReactNode) {
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>{page}</QueryClientProvider>
    )
  );
  await settle();
}

function type(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    'value'
  )!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
}

function radio(name: string, value: string) {
  return container.querySelector<HTMLInputElement>(
    `input[name="${name}"][value="${value}"]`
  )!;
}

function button(text: string) {
  return [...container.querySelectorAll('button')].find(
    (item) => item.textContent?.trim() === text
  )!;
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(createAssignmentStyle).mockClear();
  vi.mocked(updateAssignmentStyle).mockClear();
  navigate.mockClear();
  styles = [];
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

it('saves a style that keeps the standard header and changes the boxes', async () => {
  await render(<NewAssignmentStylePage />);
  await act(async () =>
    type(container.querySelector<HTMLInputElement>('#style-name')!, 'Lined')
  );
  await act(async () => radio('answer-label', 'question').click());
  await act(async () => radio('answer-space', 'grid').click());
  await act(async () =>
    container.querySelector<HTMLElement>('#answer-border')!.click()
  );
  expect(container.textContent).toContain('Question 1  (10 points)');

  await act(async () => button('Save style').click());
  await settle();
  expect(createAssignmentStyle).toHaveBeenCalledWith({
    name: 'Lined',
    boxes: { label: 'question', space: 'grid', border: true },
    font: 'serif',
  });
  expect(navigate).toHaveBeenCalledWith({ to: '/settings' });
});

it('asks for the blank assignment before saving a style with its own header', async () => {
  await render(<NewAssignmentStylePage />);
  await act(async () =>
    type(container.querySelector<HTMLInputElement>('#style-name')!, 'Dept')
  );
  await act(async () =>
    container
      .querySelectorAll<HTMLInputElement>('input[name="header"]')[1]
      .click()
  );
  expect(container.textContent).toContain('Drop a blank assignment here.');
  await act(async () => button('Save style').click());
  await settle();
  expect(createAssignmentStyle).not.toHaveBeenCalled();
  expect(container.textContent).toContain(
    'Upload the blank assignment, or use the standard header.'
  );
});

it('edits only the name, boxes and font of a saved style', async () => {
  styles = [
    {
      id: 'lined',
      name: 'Lined',
      page_size: [612, 792],
      page_url: null,
      header: null,
      name_field: null,
      student_id_field: null,
      title: null,
      boxes: { label: 'standard', space: 'lined', border: false },
      font: 'serif',
    },
  ];
  await render(<EditAssignmentStylePage />);
  expect(container.textContent).toContain('Edit Lined');
  expect(radio('header', 'standard').checked).toBe(true);
  expect(radio('answer-space', 'lined').checked).toBe(true);
  await act(async () => radio('answer-space', 'blank').click());
  await act(async () => button('Save changes').click());
  await settle();
  expect(updateAssignmentStyle).toHaveBeenCalledWith('lined', {
    name: 'Lined',
    boxes: { label: 'standard', space: 'blank', border: false },
    font: 'serif',
    built_header: null,
  });
});

it('builds a header from the starter and saves it with the font', async () => {
  vi.mocked(previewAssignmentStyle).mockClear();
  await render(<NewAssignmentStylePage />);
  await act(async () =>
    type(container.querySelector<HTMLInputElement>('#style-name')!, 'Built')
  );
  await act(async () => radio('header', 'built').click());
  await settle();
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 650));
  });
  expect(previewAssignmentStyle).toHaveBeenCalledTimes(1);
  await act(async () =>
    type(container.querySelector<HTMLInputElement>('#row-0-left')!, 'MATH 101')
  );
  await act(async () => button('Save style').click());
  await settle();
  const saved = vi.mocked(createAssignmentStyle).mock.calls[0][0];
  expect(saved.name).toBe('Built');
  expect(saved.font).toBe('serif');
  expect(saved.built_header?.rows[0].left).toBe('MATH 101');
});

it('loads and saves the built header of a saved style', async () => {
  styles = [
    {
      id: 'lined',
      name: 'Mine',
      page_size: [612, 792],
      page_url: null,
      header: null,
      name_field: null,
      student_id_field: null,
      title: null,
      boxes: { label: 'standard', space: 'lined', border: false },
      font: 'times',
      built_header: starter,
    },
  ];
  await render(<EditAssignmentStylePage />);
  expect(radio('header', 'built').checked).toBe(true);
  expect(container.querySelector<HTMLInputElement>('#row-0-left')!.value).toBe(
    'Course name'
  );
  await act(async () => button('Save changes').click());
  await settle();
  expect(updateAssignmentStyle).toHaveBeenCalledWith('lined', {
    name: 'Mine',
    boxes: { label: 'standard', space: 'lined', border: false },
    font: 'times',
    built_header: starter,
  });
});
