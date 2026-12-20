// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ButtonHTMLAttributes, ReactElement, ReactNode } from 'react';
import { OpenCourseCopyButton, SaveCourseCopyForm } from './course-copy';
import { DeleteCourseButton } from './delete-course-button';
import {
  openCourseCopy,
  saveCourseCopy,
  uploadCourseCopy,
  type CopyJob,
} from '@/api/course-copies';
import { deleteCourse } from '@/api/workspace';
import { passphraseProblem } from '@/lib/course-copy';
import { setPreference } from '@/stores/preferences';

const state = vi.hoisted(() => ({ atComputer: true }));

const readyJob: CopyJob = {
  id: 'job-1',
  workspace_id: 'course-1',
  status: 'ready',
  message: 'Ready to download.',
  filename: 'CS 101 – 2026-12-06.gradercraft-copy',
  size: 23_300_000,
  encrypted: true,
  missing: 0,
  remember_error: '',
};

vi.mock('@/api/course-copies', () => ({
  courseCopySuffix: '.gradercraft-copy',
  saveCourseCopy: vi.fn(),
  copyJobQuery: (id: string) => ({
    queryKey: ['course-copies', id],
    queryFn: async () => ({ ...readyJob, id }),
  }),
  copyFileUrl: (id: string) => `/api/course-copies/${id}/file`,
  uploadCourseCopy: vi.fn(),
  openCourseCopy: vi.fn(),
}));
vi.mock('@/api/server', () => ({
  serverInfoQuery: {
    queryKey: ['server'],
    queryFn: async () => ({ id: 'server', can_quit: state.atComputer }),
  },
}));
vi.mock('@/api/workspace', () => ({ deleteCourse: vi.fn() }));
vi.mock('@/api/next-term', () => ({
  freedSpaceQuery: (id: string) => ({
    queryKey: ['freed-space', id],
    queryFn: async () => ({ bytes: 49_807_360 }),
  }),
}));
vi.mock('./ui/alert-dialog', () => {
  const Box = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
  const Plain = ({
    children,
    ...props
  }: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: string }) => {
    delete props.variant;
    return <button {...props}>{children}</button>;
  };
  return {
    AlertDialog: Box,
    AlertDialogContent: Box,
    AlertDialogHeader: Box,
    AlertDialogFooter: Box,
    AlertDialogTitle: Box,
    AlertDialogDescription: Box,
    AlertDialogTrigger: ({ children }: { children?: ReactNode }) => (
      <button type="button">{children}</button>
    ),
    AlertDialogCancel: Plain,
    AlertDialogAction: Plain,
  };
});

let root: Root;
let container: HTMLDivElement;
let client: QueryClient;

async function settle() {
  for (let i = 0; i < 4; i++)
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
}

/** The last button whose text starts with `text` (a SteadyLabel also holds its busy words). */
function button(text: string) {
  return [...container.querySelectorAll('button')]
    .filter((item) => item.textContent?.trim().startsWith(text))
    .at(-1)!;
}

async function click(element: HTMLElement) {
  await act(async () => element.click());
  await settle();
}

async function type(input: HTMLInputElement, value: string) {
  await act(async () => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      'value'
    )!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
}

function field(label: string) {
  const element = [...container.querySelectorAll('label')].find(
    (item) => item.textContent?.trim() === label
  )!;
  return container.querySelector<HTMLInputElement>(
    `[id="${element.htmlFor}"]`
  )!;
}

async function submit(formId: string) {
  await act(async () =>
    container
      .querySelector<HTMLFormElement>(`[id="${formId}"]`)!
      .requestSubmit()
  );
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

const course = { id: 'course-1', number: 'CS 101' };

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(saveCourseCopy)
    .mockReset()
    .mockResolvedValue({ ...readyJob, status: 'saving' });
  vi.mocked(uploadCourseCopy).mockReset();
  vi.mocked(openCourseCopy).mockReset();
  vi.mocked(deleteCourse).mockReset().mockResolvedValue(undefined);
  state.atComputer = true;
  setPreference('encryptCourseCopies', true);
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
});

it('asks for a passphrase of 8 characters, typed twice the same', () => {
  expect(passphraseProblem('short', 'short')).toMatch(/at least 8/);
  expect(passphraseProblem('long enough', 'long enoug')).toMatch(/different/);
  expect(passphraseProblem('long enough', 'long enough')).toBeUndefined();
});

it('saves an encrypted copy, remembers the passphrase if asked, and downloads it', async () => {
  const clicked = vi
    .spyOn(HTMLAnchorElement.prototype, 'click')
    .mockImplementation(() => {});
  const ready = vi.fn();
  await render(
    <SaveCourseCopyForm course={course} formId="save" onReady={ready} />
  );
  expect(container.textContent).toContain(
    'nobody, including you, can open the copy'
  );

  await type(field('Passphrase'), 'correct horse');
  await type(field('Passphrase again'), 'correct hose');
  await submit('save');
  expect(container.textContent).toContain('The two passphrases are different.');
  expect(saveCourseCopy).not.toHaveBeenCalled();

  await type(field('Passphrase again'), 'correct horse');
  await click(
    container.querySelector<HTMLInputElement>('input[type="checkbox"]') ??
      container.querySelector<HTMLElement>('[role="checkbox"]')!
  );
  await submit('save');
  expect(saveCourseCopy).toHaveBeenCalledWith(
    'course-1',
    'correct horse',
    true
  );
  expect(container.textContent).toContain(
    'CS 101 – 2026-12-06.gradercraft-copy'
  );
  expect(clicked).toHaveBeenCalledTimes(1);
  expect(ready).toHaveBeenCalledWith(
    expect.objectContaining({ status: 'ready' })
  );
  clicked.mockRestore();
});

it('offers Remember only to the person at this computer', async () => {
  state.atComputer = false;
  await render(<SaveCourseCopyForm course={course} formId="save" />);
  expect(field('Passphrase')).toBeTruthy();
  expect(container.textContent).not.toContain('Remember on this computer');
});

it('saves a plain copy when encryption is turned off', async () => {
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  setPreference('encryptCourseCopies', false);
  await render(<SaveCourseCopyForm course={course} formId="save" />);
  expect(container.querySelector('input[type="password"]')).toBeNull();
  await submit('save');
  expect(saveCourseCopy).toHaveBeenCalledWith('course-1', null, false);
});

it('opens a remembered copy without asking for its passphrase', async () => {
  vi.mocked(uploadCourseCopy).mockResolvedValue({
    id: 'up-1',
    filename: 'c.gradercraft-copy',
    locked: true,
    remembered: true,
  });
  vi.mocked(openCourseCopy).mockReturnValue(new Promise(() => {}));
  await render(<OpenCourseCopyButton />);
  const input = field('Course copy file');
  const file = new File(['x'], 'c.gradercraft-copy');
  Object.defineProperty(input, 'files', { value: [file] });
  await act(async () =>
    input.dispatchEvent(new Event('change', { bubbles: true }))
  );
  await settle();
  expect(container.textContent).toContain(
    'This computer remembers its passphrase.'
  );
  expect(container.querySelector('input[type="password"]')).toBeNull();
  await click(button('Open as a new course'));
  expect(openCourseCopy).toHaveBeenCalledWith('up-1', null);
});

it('asks for the passphrase of a locked copy this computer does not know', async () => {
  vi.mocked(uploadCourseCopy).mockResolvedValue({
    id: 'up-2',
    filename: 'c.gradercraft-copy',
    locked: true,
    remembered: false,
  });
  vi.mocked(openCourseCopy).mockReturnValue(new Promise(() => {}));
  await render(<OpenCourseCopyButton />);
  const input = field('Course copy file');
  Object.defineProperty(input, 'files', {
    value: [new File(['x'], 'c.gradercraft-copy')],
  });
  await act(async () =>
    input.dispatchEvent(new Event('change', { bubbles: true }))
  );
  await settle();
  expect(button('Open as a new course').disabled).toBe(true);
  await type(field('Passphrase'), 'my passphrase');
  await click(button('Open as a new course'));
  expect(openCourseCopy).toHaveBeenCalledWith('up-2', 'my passphrase');
});

it('offers a course copy before deleting, and still lets you delete without one', async () => {
  const deleted = vi.fn();
  await render(<DeleteCourseButton course={course} onDeleted={deleted} />);
  expect(button('Save a course copy first')).toBeTruthy();
  expect(container.textContent).not.toContain('Type CS 101 to confirm');

  await click(button('Delete without a copy'));
  expect(container.textContent).toContain('Type CS 101 to confirm');
  await type(field('Type CS 101 to confirm'), 'CS 101');
  await click(button('Delete course'));
  expect(deleteCourse).toHaveBeenCalledWith('course-1', 'CS 101');
  expect(deleted).toHaveBeenCalled();
});

it('goes from a saved copy on to the delete confirmation', async () => {
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  setPreference('encryptCourseCopies', false);
  await render(<DeleteCourseButton course={course} onDeleted={() => {}} />);
  await click(button('Save a course copy first'));
  await click(button('Save course copy'));
  expect(saveCourseCopy).toHaveBeenCalledWith('course-1', null, false);
  await click(button('Continue to delete'));
  expect(container.textContent).toContain(
    'Check that CS 101 – 2026-12-06.gradercraft-copy finished downloading first.'
  );
});

it('says how much space deleting frees', async () => {
  await render(<DeleteCourseButton course={course} onDeleted={() => {}} />);
  expect(container.textContent).toContain('Frees 47.5 MB.');
  await click(button('Delete without a copy'));
  expect(container.textContent).toContain('Frees 47.5 MB.');
});

it('archives: starts at saving a copy, then the same delete confirmation', async () => {
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  setPreference('encryptCourseCopies', false);
  const deleted = vi.fn();
  await render(
    <DeleteCourseButton archive course={course} onDeleted={deleted} />
  );
  expect(button('Archive course…')).toBeTruthy();
  expect(container.textContent).toContain('Archive CS 101: save a copy');
  expect(container.textContent).toContain('Frees 47.5 MB.');
  expect(container.textContent).not.toContain('Delete without a copy');
  await click(button('Save course copy'));
  expect(saveCourseCopy).toHaveBeenCalledWith('course-1', null, false);
  await click(button('Continue to delete'));
  expect(container.textContent).toContain('Archive CS 101?');
  await type(field('Type CS 101 to confirm'), 'CS 101');
  await click(button('Delete course'));
  expect(deleteCourse).toHaveBeenCalledWith('course-1', 'CS 101');
  expect(deleted).toHaveBeenCalled();
});
