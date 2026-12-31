/** The This computer page and the icon that opens it, with no course open. */
// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider } from '@tanstack/react-router';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { authQuery, type AuthStatus } from '@/api/auth';
import { serverInfoQuery, type ServerInfo } from '@/api/server';
import type { HealthReport } from '@/api/setup';
import type { UpdateCheck } from '@/api/updates';
import { coursesQuery } from '@/api/workspace';
import { createAppRouter } from '@/router';
import { setPreference } from '@/stores/preferences';

/** What the stand-in for GitHub finds. */
const newer: UpdateCheck = {
  current_version: '0.1.0',
  latest_version: '0.2.0',
  newer: true,
  download_url: 'https://github.com/x/releases/download/v0.2.0/Mac.dmg',
  release_url: 'https://github.com/x/releases/tag/v0.2.0',
};

const report: HealthReport = {
  status: 'degraded',
  platform: 'macos',
  checks: [
    {
      name: 'GraderCraft',
      status: 'ready',
      detail: 'Version 0.1.0.',
      impact: '',
      fix: '',
    },
    {
      name: 'Local AI (Ollama)',
      status: 'degraded',
      detail: 'Running, without its model.',
      impact: 'The local model can’t be used.',
      fix: 'ollama pull qwen3.5:9b',
    },
  ],
};

let root: Root;
let container: HTMLDivElement;
/** The addresses asked for; only the health check has an answer. */
let asked: string[];
/** The answer to a check for updates: a version, or why it failed. */
let checked: () => Response;

beforeEach(() => {
  asked = [];
  checked = () => Response.json(newer);
  setPreference('checkForUpdates', false);
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', async (request: Request) => {
    const path = new URL(request.url).pathname;
    asked.push(request.method === 'POST' ? `POST ${path}` : path);
    if (path === '/api/help/update')
      return request.method === 'POST' ? checked() : Response.json(null);
    return path === '/api/help/health'
      ? Response.json(report)
      : Response.json({ detail: 'Not in this test.' }, { status: 404 });
  });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

/** Open `path` with no courses, at this computer or away from it. */
async function open(path: string, atComputer: boolean) {
  window.history.replaceState(null, '', path);
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity, retry: false } },
  });
  client.setQueryData(authQuery.queryKey, {
    enabled: false,
    user: null,
    admin: false,
    role: null,
  } as AuthStatus);
  client.setQueryData(serverInfoQuery.queryKey, {
    can_quit: atComputer,
  } as ServerInfo);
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

const icon = () =>
  container.querySelector<HTMLAnchorElement>('a[aria-label^="This computer"]');

it('checks this computer without a course, and says how to fix it', async () => {
  await open('/computer', true);
  await vi.waitFor(() =>
    expect(container.textContent).toContain('Version 0.1.0.')
  );
  expect(asked).toContain('/api/help/health');
  // Only the row that is not ready says what to do.
  expect(container.querySelectorAll('pre')).toHaveLength(1);
  expect(container.textContent).toContain('ollama pull qwen3.5:9b');
  expect(icon()?.getAttribute('aria-current')).toBe('page');
});

it('opens from the icon on the start-up page', async () => {
  const router = await open('/', true);
  await vi.waitFor(() => expect(icon()).not.toBeNull());
  await act(async () => icon()!.click());
  await vi.waitFor(() =>
    expect(router.state.location.pathname).toBe('/computer')
  );
});

it('has the icon beside an empty course list, for the person at this computer only', async () => {
  await open('/courses', true);
  await vi.waitFor(() => expect(icon()).not.toBeNull());
  await act(async () => root.unmount());
  root = createRoot(container);
  await open('/courses', false);
  await vi.waitFor(() =>
    expect(container.querySelector('[title="Appearance"]')).not.toBeNull()
  );
  expect(icon()).toBeNull();
});

const button = (text: string) =>
  [...container.querySelectorAll('button')].find(
    (item) => item.textContent === text
  );

it('asks for a newer version only when told to, then offers its installer', async () => {
  await open('/computer', true);
  await vi.waitFor(() => expect(button('Check for updates')).toBeDefined());
  expect(asked).not.toContain('POST /api/help/update');
  expect(icon()?.title).toBe('This computer');

  await act(async () => button('Check for updates')!.click());
  await vi.waitFor(() =>
    expect(container.textContent).toContain('Version 0.2.0 is available.')
  );
  expect(
    container.querySelector(`a[href="${newer.download_url}"]`)?.textContent
  ).toContain('Download version 0.2.0');
  expect(container.textContent).toContain('drag GraderCraft to Applications');
  expect(icon()?.title).toBe('This computer: update available');
});

it('says when GraderCraft is up to date', async () => {
  checked = () =>
    Response.json({ ...newer, current_version: '0.2.0', newer: false });
  await open('/computer', true);
  await vi.waitFor(() => expect(button('Check for updates')).toBeDefined());
  await act(async () => button('Check for updates')!.click());
  await vi.waitFor(() =>
    expect(container.textContent).toContain('GraderCraft is up to date.')
  );
  expect(container.textContent).not.toContain('Download version');
});

it('says why a check could not be made', async () => {
  checked = () =>
    Response.json({ detail: 'Could not reach GitHub.' }, { status: 503 });
  await open('/computer', true);
  await vi.waitFor(() => expect(button('Check for updates')).toBeDefined());
  await act(async () => button('Check for updates')!.click());
  await vi.waitFor(() =>
    expect(container.textContent).toContain('Could not reach GitHub.')
  );
});

it('marks the icon by itself once automatic checks are on', async () => {
  setPreference('checkForUpdates', true);
  await open('/courses', true);
  await vi.waitFor(() =>
    expect(icon()?.title).toBe('This computer: update available')
  );
});

it('offers no updates to someone away from this computer', async () => {
  setPreference('checkForUpdates', true);
  await open('/computer', false);
  await vi.waitFor(() =>
    expect(container.textContent).toContain('Version 0.1.0.')
  );
  expect(button('Check for updates')).toBeUndefined();
  expect(asked).not.toContain('POST /api/help/update');
});
