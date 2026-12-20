/** The start-up page: what it shows, and the setting that skips it. */
// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider } from '@tanstack/react-router';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { authQuery, type AuthStatus } from '@/api/auth';
import { computerQuery, type ComputerDetails } from '@/api/help';
import { coursesQuery } from '@/api/workspace';
import { StartPageSettings } from '@/components/start-page-settings';
import { createAppRouter } from '@/router';
import { setPreference, usePreferences } from '@/stores/preferences';

let root: Root;
let container: HTMLDivElement;
/** Nothing here may reach a real server. */
const fetched = vi.fn(async (request: Request | string) => {
  throw new Error(`Unexpected request: ${String(request)}`);
});

beforeEach(() => {
  fetched.mockClear();
  vi.stubGlobal('fetch', fetched);
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  window.history.replaceState(null, '', '/');
  setPreference('skipStartPage', false);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

/** Open the app at `/` with the server's answers already in place. */
async function open(auth: Partial<AuthStatus>) {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity, retry: false } },
  });
  client.setQueryData(authQuery.queryKey, {
    enabled: false,
    user: null,
    admin: false,
    role: null,
    ...auth,
  });
  // The server tells its version only to someone who may use it.
  if (!auth.enabled)
    client.setQueryData(computerQuery.queryKey, {
      app_version: '0.1.0',
    } as ComputerDetails);
  client.setQueryData(coursesQuery.queryKey, []);
  const router = createAppRouter(client);
  await act(async () => {
    root.render(
      <QueryClientProvider client={client}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    );
    await router.load();
  });
  return router;
}

it('shows the version, a tip that can change, and what is new', async () => {
  const router = await open({});
  await vi.waitFor(() => expect(container.textContent).toContain('Tip'));
  expect(router.state.location.pathname).toBe('/');
  expect(container.textContent).toContain('Version 0.1.0');
  expect(container.textContent).toContain("What's new in version 0.1.0");
  const tip = () =>
    container.querySelector('[aria-labelledby=start-tip] [aria-live]')!
      .textContent;
  const first = tip();
  const another = [...container.querySelectorAll('button')].find((button) =>
    button.textContent?.includes('Another tip')
  )!;
  await act(async () => another.click());
  expect(tip()).not.toBe(first);
});

it('opens on the courses once the page is skipped', async () => {
  setPreference('skipStartPage', true);
  const router = await open({});
  expect(router.state.location.pathname).toBe('/courses');
});

it('still shows the page to someone who has to sign in', async () => {
  setPreference('skipStartPage', true);
  const router = await open({ enabled: true });
  expect(router.state.location.pathname).toBe('/');
  await vi.waitFor(() => expect(container.textContent).toContain('Sign in'));
  expect(container.textContent).not.toContain('Version 0.1.0');
  expect(fetched).not.toHaveBeenCalled();
});

it('has a checkbox that is off until it is ticked', async () => {
  await act(async () => root.render(<StartPageSettings />));
  const checkbox = container.querySelector<HTMLInputElement>('input')!;
  expect(checkbox.checked).toBe(false);
  await act(async () => checkbox.click());
  expect(usePreferences.getState().skipStartPage).toBe(true);
});
