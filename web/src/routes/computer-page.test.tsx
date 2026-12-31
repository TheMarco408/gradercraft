/** The This computer page and the icon that opens it, with no course open. */
// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider } from '@tanstack/react-router';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { authQuery, type AuthStatus } from '@/api/auth';
import { serverInfoQuery, type ServerInfo } from '@/api/server';
import type { CoursesFolder } from '@/api/help';
import type { HealthReport } from '@/api/setup';
import type { UpdateCheck, UpdateInstall } from '@/api/updates';
import { coursesQuery } from '@/api/workspace';
import { repositoryUrl } from '@/lib/repository';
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
      name: 'Courses folder',
      status: 'ready',
      detail: 'New courses go in ~/GraderCraft.',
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

/** An app that can replace itself, with nothing going on. */
const ready: UpdateInstall = {
  available: true,
  status: 'idle',
  version: null,
  downloaded: 0,
  total: null,
  message: '',
  busy: [],
};

/** One course in the courses folder, and nothing unexpected. */
const tidy: CoursesFolder = {
  folder: '~/GraderCraft',
  exists: true,
  courses: 1,
  courses_bytes: 75_000_000,
  elsewhere: 0,
  unlisted: [],
};

let root: Root;
/** What is in the courses folder, and the answer to opening it. */
let folder: CoursesFolder;
let shown: () => Response;
/** What reading and starting the update answer; reading may also throw. */
let installState: () => Response;
let started: () => Response;
/** The page's cache, to stand in for work left by another page. */
let cache: QueryClient;
let container: HTMLDivElement;
/** The addresses asked for; only the health check has an answer. */
let asked: string[];
/** The answer to a check for updates: a version, or why it failed. */
let checked: () => Response;

beforeEach(() => {
  asked = [];
  folder = tidy;
  shown = () => new Response(null, { status: 204 });
  checked = () => Response.json(newer);
  installState = () => Response.json({ ...ready, available: false });
  started = () =>
    Response.json({ ...ready, status: 'downloading' }, { status: 202 });
  setPreference('checkForUpdates', false);
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('fetch', async (request: Request) => {
    const path = new URL(request.url).pathname;
    asked.push(request.method === 'POST' ? `POST ${path}` : path);
    if (path === '/api/help/update')
      return request.method === 'POST' ? checked() : Response.json(null);
    if (path === '/api/help/update/install')
      return request.method === 'POST' ? started() : installState();
    if (path === '/api/help/courses-folder') return Response.json(folder);
    if (path === '/api/help/courses-folder/show') return shown();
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
    can_open_folders: atComputer,
  } as ServerInfo);
  client.setQueryData(coursesQuery.queryKey, []);
  cache = client;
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

it('has the GitHub link left of the icon, and a title that opens the courses', async () => {
  await open('/computer', true);
  await vi.waitFor(() => expect(icon()).not.toBeNull());
  const github = icon()!.previousElementSibling;
  expect(github?.getAttribute('href')).toBe(repositoryUrl);
  // In the desktop app only a new-tab link opens the person's own browser.
  expect(github?.getAttribute('target')).toBe('_blank');
  expect(
    container
      .querySelector('a[aria-label="GraderCraft: all courses"]')
      ?.getAttribute('href')
  ).toBe('/courses');
});

it('has a Home icon first among the bottom icons, marked on the courses page', async () => {
  const home = () =>
    container.querySelector('a[aria-label="Home: all courses"]');
  await open('/computer', true);
  await vi.waitFor(() => expect(icon()).not.toBeNull());
  expect(home()?.getAttribute('href')).toBe('/courses');
  expect(home()?.getAttribute('aria-current')).toBeNull();
  expect(icon()!.parentElement?.firstElementChild).toBe(home());

  await act(async () => root.unmount());
  root = createRoot(container);
  await open('/courses', true);
  await vi.waitFor(() =>
    expect(home()?.getAttribute('aria-current')).toBe('page')
  );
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
  await vi.waitFor(() =>
    expect(
      container.querySelector(`a[href="${newer.download_url}"]`)?.textContent
    ).toContain('Download version 0.2.0')
  );
  expect(button('Update and restart')).toBeUndefined();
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

it('shows the space courses use, and opens their folder', async () => {
  await open('/computer', true);
  await vi.waitFor(() =>
    expect(container.textContent).toContain('1 course here uses 75 MB.')
  );
  expect(container.textContent).not.toContain('not on your course list');
  await act(async () => button('Open folder')!.click());
  expect(asked).toContain('POST /api/help/courses-folder/show');

  shown = () => Response.json({ detail: 'It is not there.' }, { status: 409 });
  await act(async () => button('Open folder')!.click());
  await vi.waitFor(() =>
    expect(container.textContent).toContain('It is not there.')
  );
});

it('names course folders that are not on the list, and looks again', async () => {
  folder = {
    ...tidy,
    courses: 2,
    elsewhere: 1,
    unlisted: [
      { name: 'bench-101', bytes: 224_000 },
      { name: 'bench-101-2', bytes: 129_000_000 },
    ],
  };
  await open('/computer', true);
  await vi.waitFor(() =>
    expect(container.textContent).toContain(
      '2 course folders here are not on your course list.'
    )
  );
  expect(container.textContent).toContain(
    '2 courses here use 75 MB. 1 more course is kept in another place.'
  );
  expect(container.textContent).toContain('bench-101-2 (129 MB)');

  folder = tidy;
  await act(async () => button('Check again')!.click());
  await vi.waitFor(() =>
    expect(container.textContent).not.toContain('bench-101')
  );
});

it('offers no folder to open before the first course', async () => {
  folder = { ...tidy, exists: false, courses: 0, courses_bytes: 0 };
  await open('/computer', true);
  await vi.waitFor(() =>
    expect(container.textContent).toContain('No courses here yet.')
  );
  expect(button('Open folder')).toBeUndefined();
});

it('does not ask about folders for someone away from this computer', async () => {
  await open('/computer', false);
  await vi.waitFor(() =>
    expect(container.textContent).toContain('New courses go in ~/GraderCraft.')
  );
  expect(asked).not.toContain('/api/help/courses-folder');
  expect(button('Open folder')).toBeUndefined();
});

/** Longer than the two seconds between reads. */
const slow = { timeout: 5000 };
const starts = () => asked.filter((a) => a === 'POST /api/help/update/install');
const dialog = () => document.querySelector('[role="alertdialog"]');
const inDialog = (text: string) =>
  [...(dialog()?.querySelectorAll('button') ?? [])].find(
    (item) => item.textContent === text
  );
const bar = () => container.querySelector('[role="progressbar"]');
const shows = (text: string) =>
  vi.waitFor(() => expect(container.textContent).toContain(text), slow);

/** Open the page of an app that can update itself, with a newer version. */
async function openUpdatable() {
  setPreference('checkForUpdates', true);
  await open('/computer', true);
  await vi.waitFor(() => expect(button('Update and restart')).toBeDefined());
}

/** Press the button named `text`, then confirm. */
async function update(text = 'Update and restart') {
  await act(async () => button(text)!.click());
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  await act(async () => inDialog('Update and restart')!.click());
}

it('updates and restarts only after a confirmation', async () => {
  installState = () => Response.json(ready);
  await openUpdatable();
  expect(container.textContent).toContain('closes and opens again');
  expect(container.textContent).toContain('See what changed');
  expect(container.textContent).not.toContain('Download version');

  await act(async () => button('Update and restart')!.click());
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
  expect(dialog()?.textContent).toContain('should save their work first');
  await act(async () => inDialog('Cancel')!.click());
  expect(starts()).toHaveLength(0);

  installState = () => Response.json({ ...ready, status: 'downloading' });
  await update();
  await vi.waitFor(() => expect(bar()).not.toBeNull());
  expect(starts()).toHaveLength(1);
});

it('waits for running work, and enables itself when it is done', async () => {
  let busy = ['Reading answers for Quiz 1.'];
  installState = () => Response.json({ ...ready, busy });
  await openUpdatable();
  await shows('Reading answers for Quiz 1.');
  expect(button('Update and restart')!.disabled).toBe(true);
  busy = [];
  await vi.waitFor(
    () => expect(button('Update and restart')!.disabled).toBe(false),
    slow
  );
});

it('waits for rubric edits that are not saved', async () => {
  installState = () => Response.json(ready);
  await openUpdatable();
  await act(async () => {
    cache.setQueryData(['rubric-editor', 'quiz', '1', null], {
      opened: [],
      rubric: [{ label: 'A' }],
      aiDraft: null,
      generation: { status: 'idle' },
    });
  });
  await shows('A rubric has changes that are not saved.');
  expect(button('Update and restart')!.disabled).toBe(true);
});

it('shows the download’s progress, then installing, then closing', async () => {
  let state: Partial<UpdateInstall> = {};
  let gone = false;
  installState = () => {
    if (gone) throw new TypeError('Failed to fetch');
    return Response.json({ ...ready, ...state });
  };
  await openUpdatable();
  state = { status: 'downloading', downloaded: 25, total: 100 };
  await update();
  await shows('Downloading… 25%');
  expect(bar()?.getAttribute('aria-valuenow')).toBe('25');
  expect(button('Update and restart')!.disabled).toBe(true);
  expect(button('Check for updates')!.disabled).toBe(true);

  state = { status: 'downloading', downloaded: 2048, total: null };
  await shows('Downloading… 2.0 KB');
  expect(bar()?.hasAttribute('aria-valuenow')).toBe(false);
  state = { status: 'installing' };
  await shows('Installing…');
  gone = true;
  await shows('GraderCraft is closing and will open again.');
  expect(container.querySelector('[role="alert"]')).toBeNull();

  // Reachable again: the real state is shown.
  gone = false;
  state = {};
  await vi.waitFor(
    () => expect(container.textContent).not.toContain('is closing'),
    slow
  );
  expect(bar()).toBeNull();
}, 20_000);

it('says why an update failed, offers the download and tries again', async () => {
  let state: Partial<UpdateInstall> = {
    status: 'failed',
    message: 'The download did not match its signature.',
  };
  installState = () => Response.json({ ...ready, ...state });
  setPreference('checkForUpdates', true);
  await open('/computer', true);
  await shows('The download did not match its signature.');
  expect(
    container.querySelector(`a[href="${newer.download_url}"]`)
  ).not.toBeNull();
  state = { status: 'downloading' };
  await update('Try again');
  await vi.waitFor(() => expect(bar()).not.toBeNull());
  expect(container.textContent).not.toContain('did not match');
  expect(starts()).toHaveLength(1);
});

it('shows why the server refused to start', async () => {
  installState = () => Response.json(ready);
  started = () =>
    Response.json({ detail: 'A scan is being split.' }, { status: 409 });
  await openUpdatable();
  await update();
  await shows('A scan is being split.');
  expect(bar()).toBeNull();
});
