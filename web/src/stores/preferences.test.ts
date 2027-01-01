import { beforeEach, expect, it, vi } from 'vitest';

const stored = new Map<string, string>();
let blocked = false;
const storage = {
  getItem: (key: string) => stored.get(key) ?? null,
  setItem: (key: string, value: string) => {
    if (blocked) throw new Error('Storage is unavailable');
    stored.set(key, value);
  },
};
let target = new EventTarget();

async function load() {
  vi.resetModules();
  target = new EventTarget();
  vi.stubGlobal('localStorage', storage);
  vi.stubGlobal('window', target);
  return import('./preferences');
}

beforeEach(() => {
  stored.clear();
  blocked = false;
});

it('reads saved preferences and falls back to defaults for invalid values', async () => {
  stored.set('gradercraft.pdf-action', 'open');
  stored.set('gradercraft.sidebar-width', '9000');
  stored.set('gradercraft.grading-shortcuts', 'yes');
  stored.set('gradercraft.encrypt-course-copies', 'maybe');
  stored.set('gradercraft.accent', 'orange');
  stored.set('gradercraft.high-contrast', '1');
  stored.set('gradercraft.interface-style', 'fancy');
  stored.set('gradercraft.grading-layout', 'diagonal');
  stored.set('gradercraft.skip-start-page', 'always');
  stored.set('gradercraft.grading-split-row', '95');
  stored.set('gradercraft.grading-side-width', 'wide');
  const { usePreferences } = await load();
  expect(usePreferences.getState()).toEqual({
    anonymousGrading: false,
    encryptCourseCopies: true,
    gradingShortcuts: true,
    gradingStart: 'first',
    gradingLayout: 'side',
    gradingView: 'answer',
    gradingSplitColumn: 50,
    gradingSplitRow: 50,
    gradingSideWidth: 416,
    gradingBindings: {},
    editorWidth: 50,
    outlineQuestionsWidth: 38,
    editorMode: 'visual',
    sidebarWidth: 256,
    sidebarExpanded: true,
    pdfAction: 'open',
    theme: 'system',
    rosterNameOrder: 'last',
    accent: 'green',
    highContrast: false,
    interfaceStyle: 'classic',
    skipStartPage: false,
    checkForUpdates: false,
  });
});

it('persists updates under the existing storage keys', async () => {
  const { setPreference, usePreferences } = await load();
  setPreference('theme', 'dark');
  setPreference('gradingShortcuts', false);
  expect(stored.get('theme')).toBe('dark');
  expect(stored.get('gradercraft.grading-shortcuts')).toBe('false');
  expect(usePreferences.getState().theme).toBe('dark');
});

it('keeps updates for this tab when storage is unavailable', async () => {
  const { setPreference, usePreferences } = await load();
  blocked = true;
  setPreference('editorWidth', 40);
  expect(usePreferences.getState().editorWidth).toBe(40);
  expect(stored.has('gradercraft.assignment-editor-width')).toBe(false);
});

it('remembers the Outline divider and ignores a size that hides a side', async () => {
  const first = await load();
  first.setPreference('outlineQuestionsWidth', 45.5);
  expect((await load()).usePreferences.getState().outlineQuestionsWidth).toBe(
    45.5
  );

  for (const value of ['5', '90', 'wide']) {
    stored.set('gradercraft.outline-questions-width', value);
    expect((await load()).usePreferences.getState().outlineQuestionsWidth).toBe(
      38
    );
  }
});

it('follows changes and removals from other tabs', async () => {
  const { usePreferences } = await load();
  stored.set('gradercraft.sidebar-expanded', 'false');
  target.dispatchEvent(
    Object.assign(new Event('storage'), {
      key: 'gradercraft.sidebar-expanded',
      storageArea: storage,
    })
  );
  expect(usePreferences.getState().sidebarExpanded).toBe(false);

  stored.clear();
  target.dispatchEvent(
    Object.assign(new Event('storage'), { key: null, storageArea: storage })
  );
  expect(usePreferences.getState().sidebarExpanded).toBe(true);
});

it('restores custom shortcuts and disabled actions after reloading', async () => {
  const { setPreference } = await load();
  setPreference('gradingBindings', { nextSubmission: 'J', clearGrade: null });
  const { usePreferences } = await load();
  expect(usePreferences.getState().gradingBindings).toEqual({
    nextSubmission: 'J',
    clearGrade: null,
  });
});

it.each([
  '{broken',
  '[]',
  '{"nextSubmission":123}',
  '{"nextSubmission":"ArrowLeft"}',
  '{"nextSubmission":"Mod+L"}',
  '{"nextSubmission":"Teleport"}',
])(
  'falls back safely for invalid or conflicting stored shortcuts: %s',
  async (value) => {
    stored.set('gradercraft.grading-bindings', value);
    const { usePreferences } = await load();
    expect(usePreferences.getState().gradingBindings).toEqual({});
  }
);

it('restores swapped bindings together and follows shortcut changes across tabs', async () => {
  stored.set(
    'gradercraft.grading-bindings',
    '{"nextSubmission":"ArrowLeft","previousSubmission":"ArrowRight"}'
  );
  const { usePreferences } = await load();
  expect(usePreferences.getState().gradingBindings).toEqual({
    nextSubmission: 'ArrowLeft',
    previousSubmission: 'ArrowRight',
  });
  stored.set('gradercraft.grading-bindings', '{"nextSubmission":"J"}');
  target.dispatchEvent(
    Object.assign(new Event('storage'), {
      key: 'gradercraft.grading-bindings',
      storageArea: storage,
    })
  );
  expect(usePreferences.getState().gradingBindings).toEqual({
    nextSubmission: 'J',
  });
});
