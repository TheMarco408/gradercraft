import { expect, it } from 'vitest';
import {
  questionNumber,
  questionOutlineEntries,
  versionHeadingLineNumber,
} from './assignment-outline';

const source = [
  '---',
  'title: Quiz',
  '---',
  '## Version A',
  '- (1 point) First',
  '## B',
  '- (1 point) Second',
].join('\n');

it('finds the nearest heading for a version above its first question', () => {
  expect(versionHeadingLineNumber(source, 'A', 5)).toBe(4);
  expect(versionHeadingLineNumber(source, 'B', 7)).toBe(6);
});

it('ignores headings at or below the first question', () => {
  expect(versionHeadingLineNumber(source, 'B', 6)).toBeNull();
  expect(versionHeadingLineNumber(source, 'C', 7)).toBeNull();
});

// Parts are lettered as printed and graded (q1a), not 1.1.
it('numbers parts with letters', () => {
  const part = (line: number) => ({
    id: `p${line}`,
    source_line: line,
    prompt: 'Part',
    points: 1,
    correct_choice_labels: [],
    outcomes: [],
    new_page: false,
  });
  const entries = questionOutlineEntries([
    {
      key: '',
      label: '',
      questions: [
        { ...part(1), id: 'q1' },
        { ...part(2), id: 'q2', subquestions: [part(3), part(4)] },
      ],
    },
  ]);

  expect(entries.map((entry) => entry.number)).toEqual(['1', '2', '2a', '2b']);
  expect(questionNumber('3', 26)).toBe('327');
});
