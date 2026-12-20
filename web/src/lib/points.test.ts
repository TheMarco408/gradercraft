import { describe, expect, it } from 'vitest';
import { isWholeOrHalf } from './points';

describe('isWholeOrHalf', () => {
  it('accepts whole and half points', () => {
    for (const value of [0, 0.5, 2, 2.5, 100])
      expect(isWholeOrHalf(value)).toBe(true);
  });

  it('refuses finer, negative and non-finite values', () => {
    for (const value of [2.25, 0.1, -1, -0.5, Infinity, NaN])
      expect(isWholeOrHalf(value)).toBe(false);
  });
});
