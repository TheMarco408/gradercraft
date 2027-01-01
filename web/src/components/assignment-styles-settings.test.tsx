// @vitest-environment happy-dom
import { act, forwardRef, type AnchorHTMLAttributes } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { AssignmentStylesSettings } from './assignment-styles-settings';
import {
  deleteAssignmentStyle,
  importAssignmentStyle,
  type AssignmentStyle,
} from '@/api/assignment-styles';

const box = { x: 0, y: 0, width: 1, height: 0.2 };
let styles: AssignmentStyle[] = [];

vi.mock('@tanstack/react-router', () => ({
  Link: forwardRef<
    HTMLAnchorElement,
    AnchorHTMLAttributes<HTMLAnchorElement> & {
      to: string;
      params?: Record<string, string>;
    }
  >(({ to, params, ...props }, ref) => (
    <a
      ref={ref}
      href={Object.entries(params ?? {}).reduce(
        (path, [key, value]) => path.replace(`$${key}`, value),
        to
      )}
      {...props}
    />
  )),
}));
vi.mock('@/api/assignment-styles', () => ({
  assignmentStylesQuery: {
    queryKey: ['assignment-styles'],
    queryFn: async () => styles,
  },
  exportAssignmentStyleUrl: (id: string) =>
    `/api/assignment-styles/${id}/export`,
  deleteAssignmentStyle: vi.fn(),
  importAssignmentStyle: vi.fn(),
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

async function render() {
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <AssignmentStylesSettings />
      </QueryClientProvider>
    )
  );
  await settle();
}

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.mocked(deleteAssignmentStyle).mockReset();
  vi.mocked(importAssignmentStyle).mockReset();
  styles = [
    {
      id: 'dept',
      name: 'Department',
      page_size: [612, 792],
      page_url: '/api/assets/a.pdf',
      header: box,
      name_field: box,
      student_id_field: null,
      title: null,
      boxes: { label: 'problem', space: 'lined', border: true },
      font: 'serif',
    },
  ];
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

it('lists styles with an export link and a way to make one', async () => {
  await render();
  expect(container.textContent).toContain('Department');
  expect(container.textContent).toContain(
    'From your assignment · Problem labels · Lined · Border'
  );
  expect(
    container
      .querySelector('a[aria-label="Edit Department"]')
      ?.getAttribute('href')
  ).toBe('/settings/styles/dept');
  const exported = container.querySelector('a[aria-label="Export Department"]');
  expect(exported?.getAttribute('href')).toBe(
    '/api/assignment-styles/dept/export'
  );
  expect(
    container.querySelector('a[href="/settings/styles/new"]')
  ).not.toBeNull();
});

it('says when the course has no styles', async () => {
  styles = [];
  await render();
  expect(container.textContent).toContain('No styles yet.');
});

it('deletes a style only after the teacher confirms', async () => {
  await render();
  const remove = container.querySelector<HTMLButtonElement>(
    'button[aria-label="Delete Department"]'
  )!;
  const choose = (label: string) =>
    act(async () =>
      [
        ...document.querySelectorAll<HTMLButtonElement>(
          '[role="alertdialog"] button'
        ),
      ]
        .find((button) => button.textContent === label)!
        .click()
    );
  // The desktop app's own question answers later, which must not count as yes.
  vi.stubGlobal('confirm', async () => false);
  await act(async () => remove.click());
  expect(document.body.textContent).toContain('Delete the style Department?');
  expect(deleteAssignmentStyle).not.toHaveBeenCalled();
  await choose('Keep it');
  expect(deleteAssignmentStyle).not.toHaveBeenCalled();

  styles = [];
  await act(async () => remove.click());
  await choose('Delete style');
  await settle();
  expect(deleteAssignmentStyle).toHaveBeenCalledWith('dept');
  expect(container.textContent).toContain('Deleted Department.');
  expect(container.textContent).toContain('No styles yet.');
});

it('imports a style file and shows what went wrong', async () => {
  await render();
  const input = container.querySelector<HTMLInputElement>(
    'input[aria-label="Import assignment style file"]'
  )!;
  const file = new File(['{}'], 'style.gcstyle.json', {
    type: 'application/json',
  });
  vi.mocked(importAssignmentStyle).mockRejectedValueOnce(
    new Error('This is not a GraderCraft assignment style file.')
  );
  Object.defineProperty(input, 'files', { value: [file], configurable: true });
  await act(async () =>
    input.dispatchEvent(new Event('change', { bubbles: true }))
  );
  await settle();
  expect(importAssignmentStyle).toHaveBeenCalledWith(file);
  expect(container.textContent).toContain(
    'This is not a GraderCraft assignment style file.'
  );
});
