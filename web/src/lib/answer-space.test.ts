import { describe, expect, it } from 'vitest';
import { clampLines, describeSpace, linesAfterDrag } from './answer-space';

const line = 22 / 792;

describe('linesAfterDrag', () => {
  it('snaps to whole lines', () => {
    expect(linesAfterDrag(4 * line, 2.4 * line, line)).toBe(6);
    expect(linesAfterDrag(4 * line, -1.6 * line, line)).toBe(2);
  });

  it('keeps at least one line and at most sixty', () => {
    expect(linesAfterDrag(4 * line, -10 * line, line)).toBe(1);
    expect(linesAfterDrag(4 * line, 100 * line, line)).toBe(60);
    expect(clampLines(0.2)).toBe(1);
  });
});

describe('describeSpace', () => {
  it('reads like the answer key', () => {
    expect(describeSpace(1)).toBe('1 line');
    expect(describeSpace(12)).toBe('12 lines');
    expect(describeSpace('rest')).toBe('Rest of the page');
    expect(describeSpace('auto')).toBe('Shares the space left');
    expect(describeSpace(null)).toBe('Shares the space left');
  });
});
