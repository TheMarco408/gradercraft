// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest';
import {
  domToMarkup,
  markupToDom,
  parseRich,
  plainText,
  runsToMarkup,
  type Run,
} from './rich-text';

describe('parseRich', () => {
  it('reads bold, italic, underline and color', () => {
    expect(
      parseRich(
        'a **b** *c* [d]{.underline} [e]{color=red} [f]{.underline color=blue}'
      )
    ).toEqual([
      { text: 'a ' },
      { text: 'b', bold: true },
      { text: ' ' },
      { text: 'c', italic: true },
      { text: ' ' },
      { text: 'd', underline: true },
      { text: ' ' },
      { text: 'e', color: 'red' },
      { text: ' ' },
      { text: 'f', underline: true, color: 'blue' },
    ]);
  });

  it('combines nested formats', () => {
    expect(parseRich('**bold *both* bold**')).toEqual([
      { text: 'bold ', bold: true },
      { text: 'both', bold: true, italic: true },
      { text: ' bold', bold: true },
    ]);
    expect(parseRich('[**x**]{color=green}')).toEqual([
      { text: 'x', bold: true, color: 'green' },
    ]);
  });

  it.each([
    '2*3*4',
    'a * b * c',
    'x**2 + y**2',
    '$a*b*c$ and $*x*$',
    'list[0]{key}',
    '[text]{color=pink}',
    '[text]{.bold}',
    'an * unclosed star',
    'snake_case_name',
    '',
    'x***y',
    '***',
  ])('prints %j as typed', (text) => {
    expect(plainText(text)).toBe(text);
  });

  it('prints escapes as the character', () => {
    expect(plainText('\\*not italic\\*')).toBe('*not italic*');
  });

  it('drops the markup in plain text', () => {
    expect(plainText('Explain **why** [this]{.underline} *works*.')).toBe(
      'Explain why this works.'
    );
  });

  it.each([
    ['***x***', [['x', true, true]]],
    [
      '**bold *both***',
      [
        ['bold ', true, false],
        ['both', true, true],
      ],
    ],
    [
      '*it **bold***',
      [
        ['it ', false, true],
        ['bold', true, true],
      ],
    ],
    [
      '**a ***b*** c**',
      [
        ['a ', true, false],
        ['b', true, true],
        [' c', true, false],
      ],
    ],
    ['x***y', [['x***y', false, false]]],
  ])('reads three stars in %j', (text, expected) => {
    expect(
      parseRich(text).map((run) => [run.text, !!run.bold, !!run.italic])
    ).toEqual(expected);
  });
});

describe('runsToMarkup', () => {
  it.each([
    'plain text',
    'Explain **why** a *hash* [table]{.underline color=red} works.',
    '**bold *both* bold**',
    '[**x** and *y*]{color=green}',
    '2*3*4 and a * b',
    'x**2 + y**2',
    '$a*b*c$ costs',
    '\\*literal\\* stars',
    'brackets \\[a\\]\\{b\\} and \\\\ slash',
    '**a** *b*',
  ])('round trips %j', (markup) => {
    const runs = parseRich(markup);
    expect(parseRich(runsToMarkup(runs))).toEqual(runs);
  });

  it('writes canonical markup', () => {
    expect(
      runsToMarkup([
        { text: 'a ' },
        { text: 'b', bold: true },
        { text: ' c', underline: true, color: 'red' },
      ])
    ).toBe('a **b**[ c]{.underline color=red}');
  });

  it('keeps spaces outside the markers', () => {
    expect(runsToMarkup([{ text: 'x ', bold: true }, { text: 'y' }])).toBe(
      '**x** y'
    );
  });

  it('escapes literal markup characters in plain text', () => {
    const runs: Run[] = [{ text: '*a* [b]{.underline} \\ $' }];
    const markup = runsToMarkup(runs);
    expect(markup).not.toBe(runs[0].text);
    expect(parseRich(markup)).toEqual(runs);
  });

  it('keeps emphasis in the middle of a word', () => {
    const runs: Run[] = [
      { text: 'un' },
      { text: 'believ', bold: true },
      { text: 'able' },
    ];
    const back = parseRich(runsToMarkup(runs));
    expect(back.map((run) => run.text).join('')).toBe('unbelievable');
    expect(back.some((run) => run.bold)).toBe(true);
  });
});

describe('DOM', () => {
  it('serializes the editor DOM to markup', () => {
    const root = document.createElement('div');
    root.innerHTML =
      'a <b>bold</b>&nbsp;<em>it</em> <u>under</u> <span data-color="red">red</span><br>x <strong><em>both</em></strong>';
    expect(domToMarkup(root)).toBe(
      'a **bold** *it* [under]{.underline} [red]{color=red} x ***both***'
    );
  });

  it('reads inline styles some browsers write', () => {
    const root = document.createElement('div');
    root.innerHTML = '<span style="font-weight: bold">x</span>';
    expect(domToMarkup(root)).toBe('**x**');
  });

  it('renders markup and reads it back', () => {
    const root = document.createElement('div');
    const markup = 'Say **hi** to [you]{.underline color=blue}.';
    markupToDom(markup, root);
    expect(root.querySelector('strong')?.textContent).toBe('hi');
    expect(root.querySelector('u')?.textContent).toBe('you');
    expect(root.querySelector('[data-color="blue"]')).not.toBeNull();
    expect(domToMarkup(root)).toBe(markup);
  });
});
