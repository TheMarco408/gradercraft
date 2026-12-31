/** Tests who counts as an instructor. Component tests replace this rule with a
 * stand-in, so the real one is checked here. */
import { expect, it, vi } from 'vitest';

// The API client reads the page's address as soon as it is imported.
vi.stubGlobal('window', {
  location: { origin: 'http://localhost', pathname: '/' },
});
const { isInstructor } = await import('./auth');

it.each([
  [undefined, false],
  [{ enabled: false }, true],
  [{ enabled: true, role: 'instructor' }, true],
  [{ enabled: true, role: 'grader' }, false],
])('knows whether %j is an instructor', (status, expected) => {
  expect(isInstructor(status as never)).toBe(expected);
});
