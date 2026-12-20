/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

// Read from disk: the test runner does not load stylesheets as text.
const css = readFileSync(new URL('../index.css', import.meta.url), 'utf8');

/** Each rule's custom properties, by selector, as written in index.css. */
function blocks() {
  const found = new Map<string, Record<string, string>>();
  for (const match of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selector = match[1].replace(/\/\*[\s\S]*?\*\//g, '').trim();
    const tokens: Record<string, string> = {};
    for (const token of match[2].matchAll(/(--[\w-]+):\s*([^;]+);/g))
      tokens[token[1]] = token[2].trim();
    found.set(selector, { ...found.get(selector), ...tokens });
  }
  return found;
}

const rules = blocks();

function tokens(...selectors: string[]) {
  return Object.assign(
    {},
    ...selectors.map((selector) => {
      const block = rules.get(selector);
      if (!block) throw new Error(`No rule for ${selector} in index.css`);
      return block;
    })
  ) as Record<string, string>;
}

function resolve(all: Record<string, string>, name: string): string {
  const value = all[name];
  if (value === undefined) throw new Error(`${name} is not set`);
  const reference = value.match(/^var\((--[\w-]+)\)$/);
  return reference ? resolve(all, reference[1]) : value;
}

/** Relative luminance (WCAG) of an `oklch(L C h)` color. */
function luminance(color: string) {
  const parts = color.match(/^oklch\(([\d.]+) ([\d.]+) ([\d.]+)\)$/);
  if (!parts) throw new Error(`Not an oklch color: ${color}`);
  const [L, C, h] = parts.slice(1).map(Number);
  const a = C * Math.cos((h * Math.PI) / 180);
  const b = C * Math.sin((h * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const linear = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ].map((value) => Math.min(Math.max(value, 0), 1));
  return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
}

function contrast(all: Record<string, string>, front: string, back: string) {
  const [x, y] = [
    luminance(resolve(all, front)),
    luminance(resolve(all, back)),
  ];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

const light = [':root'];
const dark = [':root', '.dark'];
const accents = ['blue', 'purple', 'gray'];
const modes = [
  ['light', light],
  ['dark', dark],
  ...accents.flatMap((accent) => [
    [`light ${accent}`, [...light, `html[data-accent='${accent}']`]],
    [
      `dark ${accent}`,
      [
        ...dark,
        `html[data-accent='${accent}']`,
        `html.dark[data-accent='${accent}']`,
      ],
    ],
  ]),
] as [string, string[]][];

it.each(modes)(
  'keeps button text readable (4.5:1) in %s',
  (_mode, selectors) => {
    const all = tokens(...selectors);
    expect(
      contrast(all, '--primary-foreground', '--primary')
    ).toBeGreaterThanOrEqual(4.5);
    expect(
      contrast(all, '--danger-foreground', '--danger')
    ).toBeGreaterThanOrEqual(4.5);
    expect(
      contrast(all, '--warning-foreground', '--warning')
    ).toBeGreaterThanOrEqual(4.5);
    // Links and checked controls use the accent as text on the page.
    expect(contrast(all, '--primary', '--background')).toBeGreaterThanOrEqual(
      4.5
    );
    expect(
      contrast(all, '--foreground', '--background')
    ).toBeGreaterThanOrEqual(4.5);
    expect(
      contrast(all, '--muted-foreground', '--background')
    ).toBeGreaterThanOrEqual(4.5);
  }
);

it.each([
  ['light', [...light, "html[data-contrast='high']"]],
  [
    'dark',
    [...dark, "html[data-contrast='high']", "html.dark[data-contrast='high']"],
  ],
] as [string, string[]][])(
  'raises text to 7:1 in high contrast, %s',
  (_mode, selectors) => {
    const all = tokens(...selectors);
    expect(
      contrast(all, '--foreground', '--background')
    ).toBeGreaterThanOrEqual(7);
    expect(
      contrast(all, '--muted-foreground', '--background')
    ).toBeGreaterThanOrEqual(7);
    expect(
      contrast(all, '--primary-foreground', '--primary')
    ).toBeGreaterThanOrEqual(4.5);
    // Borders of inputs stand out from the page (3:1, WCAG non-text contrast).
    expect(contrast(all, '--input', '--background')).toBeGreaterThanOrEqual(3);
  }
);

it('keeps red and amber the same whatever the accent', () => {
  for (const accent of accents) {
    const block = rules.get(`html[data-accent='${accent}']`)!;
    expect(Object.keys(block).sort()).toEqual([
      '--primary',
      '--primary-foreground',
    ]);
  }
});

// Modern style: rubric credit colors. The points chip is text on
// the color (4.5:1); the item's edge and outline sit on the page (3:1).
it.each([
  ['light', light],
  ['dark', dark],
] as [string, string[]][])(
  'keeps the credit colors readable in %s',
  (_mode, selectors) => {
    const all = tokens(...selectors);
    for (const credit of ['full', 'partial', 'none', 'bonus']) {
      expect(
        contrast(all, `--credit-${credit}-foreground`, `--credit-${credit}`),
        credit
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrast(all, `--credit-${credit}`, '--background'),
        credit
      ).toBeGreaterThanOrEqual(3);
      expect(
        contrast(all, `--credit-${credit}`, '--card'),
        credit
      ).toBeGreaterThanOrEqual(3);
    }
  }
);

it('changes only shape, motion and chart colors in the Modern style, never text or buttons', () => {
  for (const selector of [
    "html[data-style='modern']",
    "html.dark[data-style='modern']",
  ]) {
    const block = rules.get(selector)!;
    for (const name of Object.keys(block))
      expect(name).toMatch(/^--(radius|chart-\d|sidebar-accent)$/);
  }
});
