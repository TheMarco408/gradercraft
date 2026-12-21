// @vitest-environment happy-dom
/**
 * The sign-in page: someone at this computer without the owner cookie is told
 * how the owner gets in; invited people still see the password form.
 */
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, expect, it, vi } from 'vitest';
import SignInPage, { OPEN_FROM_THE_APP } from './sign-in-page';
import { safeNext } from '@/lib/safe-next';

let enabled = true;
// Whether the page's own check finds this browser to be the owner.
let owner = false;
const ownerChecks = vi.fn(async () => owner);
vi.mock('@/api/auth', () => ({
  authStatus: async () => ({ enabled, user: null, admin: false, role: null }),
  isOwnerHere: () => ownerChecks(),
  acceptInvite: vi.fn(),
  signIn: vi.fn(),
}));

let root: Root | undefined;
let container: HTMLElement | undefined;

/** Show the page as opened at `address`. */
async function show(address: string) {
  (
    window as unknown as { happyDOM: { setURL: (url: string) => void } }
  ).happyDOM.setURL(address);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  await act(async () => root!.render(<SignInPage />));
  // Let the status the page asks for arrive.
  await act(async () => {});
  return container;
}

afterEach(() => {
  act(() => root?.unmount());
  container?.remove();
  enabled = true;
  owner = false;
  ownerChecks.mockClear();
  vi.restoreAllMocks();
});

it('tells someone at this computer how the owner gets in', async () => {
  const page = await show('http://127.0.0.1:8100/auth/login?next=/');
  expect(page.textContent).toContain(OPEN_FROM_THE_APP);
  expect(OPEN_FROM_THE_APP).toBe(
    'Open GraderCraft from its app, or use the link shown where you started it.'
  );
  // Invited people can still sign in with a password.
  expect(page.querySelector('form')).not.toBeNull();
});

it('shows only the way in when sign-in is off', async () => {
  enabled = false;
  const page = await show('http://localhost:8100/auth/login');
  expect(page.textContent).toContain(OPEN_FROM_THE_APP);
  expect(page.querySelector('h1')?.textContent).toBe('Open GraderCraft');
  expect(page.querySelector('form')).toBeNull();
});

it('does not tell people on another computer to open the app', async () => {
  const page = await show('https://grading.school.edu/auth/login');
  expect(page.textContent).not.toContain(OPEN_FROM_THE_APP);
  expect(page.querySelector('form')).not.toBeNull();
});

it('goes on by itself when the cookie was only left out on arrival', async () => {
  // Arriving from another site, the browser left the owner cookie out; the
  // page's own request carries it.
  owner = true;
  const replace = vi
    .spyOn(window.location, 'replace')
    .mockImplementation(() => {});
  const page = await show('http://127.0.0.1:8100/auth/login?next=/courses/c1');
  expect(ownerChecks).toHaveBeenCalledTimes(1);
  expect(replace).toHaveBeenCalledWith('/courses/c1');
  expect(page.textContent).not.toContain(OPEN_FROM_THE_APP);
});

it('checks once, then says how to get in', async () => {
  const page = await show('http://localhost:8100/auth/login?next=/');
  expect(ownerChecks).toHaveBeenCalledTimes(1);
  expect(page.textContent).toContain(OPEN_FROM_THE_APP);
});

it('does not check from another computer', async () => {
  await show('https://grading.school.edu/auth/login');
  expect(ownerChecks).not.toHaveBeenCalled();
});

it('goes on only to a page of this server', () => {
  expect(safeNext('/courses/c1?x=1')).toBe('/courses/c1?x=1');
  for (const elsewhere of [
    undefined,
    '',
    'https://evil.example/',
    '//evil.example/',
    '/\\evil.example/',
    'javascript:alert(1)',
  ]) {
    expect(safeNext(elsewhere)).toBe('/');
  }
});
