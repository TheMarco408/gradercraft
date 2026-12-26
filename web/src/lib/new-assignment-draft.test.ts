// @vitest-environment happy-dom
/** Tests what is stored for an unfinished assignment, and when. */
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  KEEP_DELAY,
  NewAssignmentDraftKeeper,
  changedInWords,
  draftTitle,
  newAssignmentDraftKey,
  readNewAssignmentDraft,
} from './new-assignment-draft';

const key = newAssignmentDraftKey('teacher');
const stored = () => readNewAssignmentDraft(key)?.source;

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-03-04T12:00:00'));
});
afterEach(() => {
  vi.unstubAllGlobals();
  localStorage.clear();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it('stores typed text within the delay, also while typing goes on', () => {
  const keeper = new NewAssignmentDraftKeeper(key);
  keeper.note('a');
  expect(stored()).toBeUndefined();
  vi.advanceTimersByTime(KEEP_DELAY - 1);
  keeper.note('ab');
  vi.advanceTimersByTime(1);
  expect(stored()).toBe('ab');
  expect(keeper.status).toBe('kept');
  expect(JSON.parse(localStorage.getItem(key)!)).toEqual({
    format: 1,
    source: 'ab',
    changedAt: new Date().toISOString(),
  });
});

it('keeps one draft per person', () => {
  const keeper = new NewAssignmentDraftKeeper(key);
  keeper.note('mine');
  keeper.flush();
  expect(
    readNewAssignmentDraft(newAssignmentDraftKey('someone else'))
  ).toBeNull();
});

it('does not keep the untouched starter, or an emptied assignment', () => {
  const keeper = new NewAssignmentDraftKeeper(key);
  keeper.start('starter');
  keeper.note('starter');
  expect(keeper.flush()).toBe(true);
  expect(localStorage.getItem(key)).toBeNull();
  keeper.note('starter, changed');
  keeper.flush();
  keeper.note('  ');
  keeper.flush();
  expect(localStorage.getItem(key)).toBeNull();
  expect(keeper.status).toBe('empty');
});

it.each([
  'not JSON',
  'null',
  '"text"',
  '{"format":2,"source":"x","changedAt":"2026-01-01"}',
  '{"format":1,"source":5,"changedAt":"2026-01-01"}',
  '{"format":1,"source":"x","changedAt":"soon"}',
])('reads damaged or unknown content as no draft: %s', (raw) => {
  localStorage.setItem(key, raw);
  expect(readNewAssignmentDraft(key)).toBeNull();
  const keeper = new NewAssignmentDraftKeeper(key);
  keeper.note('new');
  keeper.flush();
  expect(stored()).toBe('new');
});

it('never replaces or removes a draft another window stored since', () => {
  const first = new NewAssignmentDraftKeeper(key);
  first.note('first');
  first.flush();
  const second = new NewAssignmentDraftKeeper(key, readNewAssignmentDraft(key));
  second.note('second');
  second.flush();

  // Nothing is written, and the first window hears its text is not safe.
  expect(first.flush()).toBe(false);
  expect(stored()).toBe('second');
  first.note('first again');
  expect(first.flush()).toBe(false);
  expect(first.status).toBe('conflict');
  first.finish();
  expect(stored()).toBe('second');
});

it('says when storage is full or turned off', () => {
  const fail = () => {
    throw new Error('full or off');
  };
  vi.stubGlobal('localStorage', { getItem: () => null, setItem: fail });
  const keeper = new NewAssignmentDraftKeeper(key);
  keeper.note('a');
  expect(keeper.flush()).toBe(false);
  expect(keeper.status).toBe('unavailable');

  vi.stubGlobal('localStorage', { getItem: fail });
  expect(new NewAssignmentDraftKeeper(key).flush()).toBe(true);
  expect(readNewAssignmentDraft(key)).toBeNull();
});

it('removes the draft once created, and no late timer writes it back', () => {
  const keeper = new NewAssignmentDraftKeeper(key);
  keeper.note('a');
  keeper.flush();
  keeper.note('ab');
  keeper.finish();
  keeper.note('abc');
  keeper.flush();
  vi.runAllTimers();
  expect(localStorage.getItem(key)).toBeNull();
});

it('names a draft by its title', () => {
  expect(draftTitle('---\ntitle: Quiz 1\n---\n')).toBe('Quiz 1');
  expect(draftTitle('---\ntitle: "Unit: forces"\n---\n')).toBe('Unit: forces');
  expect(draftTitle('- (2 points) title: no')).toBe('Untitled assignment');
  expect(draftTitle('---\ntitle:\n---\n')).toBe('Untitled assignment');
});

it('says in words when a draft was changed', () => {
  const at = (iso: string) => changedInWords(new Date(iso).toISOString());
  expect(at('2026-03-04T11:59:30')).toBe('just now');
  expect(at('2026-03-04T11:59:00')).toBe('1 minute ago');
  expect(at('2026-03-04T11:30:00')).toBe('30 minutes ago');
  expect(at('2026-03-04T08:00:00')).toMatch(/^today at /);
  expect(at('2026-03-03T08:00:00')).toMatch(/^yesterday at /);
  expect(at('2026-02-01T08:00:00')).toMatch(/^on .* at /);
});
