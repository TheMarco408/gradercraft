import { expect, it } from 'vitest';
import { starterKey } from './standard-rubric';

// Start assignment's first question gets the standard rubric too.
it('starts a key with one empty question and the standard rubric', () => {
  expect(starterKey(10, 0.5)).toBe(
    [
      '---',
      'title: Untitled assignment',
      '---',
      '',
      '- (10 points)',
      '  - **Rubric**',
      '    - Correct (+0)',
      '    - Partially Correct (-5)',
      '    - Incorrect (-10)',
      '',
    ].join('\n')
  );
});

it('follows the course points and partial credit', () => {
  expect(starterKey(5, 0.5)).toContain('- Partially Correct (-2.5)');
  expect(starterKey(4, 0)).toContain('- Partially Correct (+0)');
});
