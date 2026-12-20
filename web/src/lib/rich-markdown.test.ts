import { describe, expect, it } from 'vitest';
import { formatLinkLook, formatToLinks } from './rich-markdown';

describe('formatToLinks', () => {
  it('turns known brackets into format links', () => {
    expect(formatToLinks('a [b]{.underline color=red} c')).toBe(
      'a [b](#gc-format-underline-red) c'
    );
    expect(formatToLinks('[**x**]{color=blue}')).toBe(
      '[**x**](#gc-format-blue)'
    );
  });

  it('leaves everything else alone', () => {
    for (const text of [
      'list[0]{key}',
      '[x]{color=pink}',
      '`[x]{.underline}`',
      '$[x]{.underline}$',
      '\\[x]{.underline}',
      'plain',
    ])
      expect(formatToLinks(text)).toBe(text);
  });

  it('reads the look back', () => {
    expect(formatLinkLook('#gc-format-underline-red')).toEqual({
      underline: true,
      color: 'red',
    });
    expect(formatLinkLook('https://x.org')).toBeNull();
  });
});
