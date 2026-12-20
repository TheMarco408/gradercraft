/**
 * Formatted text in question text, kept in step with
 * `pdf/generate/rich_text.rs` in `gradercraft-core`. The markup is `**bold**`, `*italic*`,
 * `[text]{.underline}` and `[text]{color=NAME}`; text that was not meant as
 * markup (`2*3*4`, `a * b`, math between `$`) stays as typed.
 */

export const RICH_COLORS = [
  'black',
  'gray',
  'red',
  'blue',
  'green',
  'purple',
  'orange',
] as const;
export type RichColor = (typeof RICH_COLORS)[number];

/** On-screen colors, close to the printed ones. */
export const RICH_COLOR_CSS: Record<RichColor, string> = {
  black: '#000000',
  gray: '#545454',
  red: '#bb1c1c',
  blue: '#1c4fd9',
  green: '#147f3d',
  purple: '#7d21cf',
  orange: '#c24000',
};

export type Run = {
  text: string;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  color?: RichColor | null;
};

const ESCAPABLE = new Set(['*', '[', ']', '{', '}', '$', '\\']);
const isAlnum = (char: string | undefined) =>
  char !== undefined && /[\p{L}\p{N}]/u.test(char);
const isSpace = (char: string | undefined) =>
  char !== undefined && /\s/u.test(char);
const isColor = (name: string): name is RichColor =>
  (RICH_COLORS as readonly string[]).includes(name);

function opens(text: string, index: number, width: number) {
  const after = index + width;
  if (after >= text.length || isSpace(text[after]) || text[after] === '*')
    return false;
  return index === 0 || !isAlnum(text[index - 1]);
}

function closes(text: string, index: number, width: number, start: number) {
  if (index <= start || isSpace(text[index - 1])) return false;
  const after = index + width;
  return after >= text.length || !(isAlnum(text[after]) || text[after] === '*');
}

/** Where a `$…$` starting at `index` ends (the closing `$`), if it does. */
export function mathEnd(text: string, index: number): number | null {
  let j = index + 1;
  while (j < text.length) {
    if (text[j] === '\\') {
      j += 2;
      continue;
    }
    if (text[j] === '$') return j > index + 1 ? j : null;
    j += 1;
  }
  return null;
}

function findCloser(text: string, start: number, delimiter: string) {
  const width = delimiter.length;
  let j = start;
  while (j < text.length) {
    const char = text[j];
    if (char === '\\') {
      j += 2;
      continue;
    }
    if (char === '$') {
      const end = mathEnd(text, j);
      if (end !== null) {
        j = end + 1;
        continue;
      }
    }
    if (char === '*') {
      if (width < 3 && text.startsWith('***', j)) {
        const last = j + 3 - width;
        if (
          j > start &&
          !isSpace(text[j - 1]) &&
          closes(text, last, width, start)
        )
          return last;
        const inner = opens(text, j, 3) ? findCloser(text, j + 3, '***') : null;
        j = inner !== null ? inner + 3 : j + 3;
        continue;
      }
      if (delimiter === '*' && text.startsWith('**', j)) {
        j += 2;
        continue;
      }
      if (text.startsWith(delimiter, j) && closes(text, j, width, start))
        return j;
    }
    j += 1;
  }
  return null;
}

/** The `]` matching the `[` at `index`. */
export function bracketEnd(text: string, index: number): number | null {
  let depth = 0;
  let j = index;
  while (j < text.length) {
    const char = text[j];
    if (char === '\\') {
      j += 2;
      continue;
    }
    if (char === '[') depth += 1;
    else if (char === ']') {
      depth -= 1;
      if (depth === 0) return j;
    }
    j += 1;
  }
  return null;
}

export function attributes(raw: string): Partial<Run> | null {
  const look: Partial<Run> = {};
  let any = false;
  for (const token of raw.split(/\s+/).filter(Boolean)) {
    if (token === '.underline') look.underline = true;
    else if (token.startsWith('color=') && isColor(token.slice(6)))
      look.color = token.slice(6) as RichColor;
    else return null;
    any = true;
  }
  return any ? look : null;
}

function parseInto(text: string, look: Run, out: Run[]) {
  let buffer = '';
  const flush = () => {
    if (buffer) {
      out.push({ ...look, text: buffer });
      buffer = '';
    }
  };
  let i = 0;
  while (i < text.length) {
    const char = text[i];
    if (char === '\\' && i + 1 < text.length && ESCAPABLE.has(text[i + 1])) {
      buffer += text[i + 1];
      i += 2;
      continue;
    }
    if (char === '$') {
      const end = mathEnd(text, i);
      if (end !== null) {
        buffer += text.slice(i, end + 1);
        i = end + 1;
        continue;
      }
    }
    if (char === '*') {
      const delimiter = text.startsWith('***', i)
        ? '***'
        : text.startsWith('**', i)
          ? '**'
          : '*';
      const width = delimiter.length;
      if (opens(text, i, width)) {
        const close = findCloser(text, i + width, delimiter);
        if (close !== null) {
          flush();
          parseInto(
            text.slice(i + width, close),
            {
              ...look,
              bold: look.bold || width >= 2,
              italic: look.italic || width === 1 || width === 3,
            },
            out
          );
          i = close + width;
          continue;
        }
      }
      buffer += text.slice(i, i + width);
      i += width;
      continue;
    }
    if (char === '[') {
      const end = bracketEnd(text, i);
      if (end !== null && text.startsWith('{', end + 1)) {
        const attrEnd = text.indexOf('}', end + 2);
        const attrs =
          attrEnd !== -1 ? attributes(text.slice(end + 2, attrEnd)) : null;
        if (attrs) {
          flush();
          parseInto(text.slice(i + 1, end), { ...look, ...attrs }, out);
          i = attrEnd + 1;
          continue;
        }
      }
    }
    buffer += char;
    i += 1;
  }
  flush();
}

const sameLook = (a: Run, b: Run) =>
  !!a.bold === !!b.bold &&
  !!a.italic === !!b.italic &&
  !!a.underline === !!b.underline &&
  (a.color ?? null) === (b.color ?? null);

/** Drop empty runs and join neighbours that look the same. */
export function mergeRuns(runs: Iterable<Run>): Run[] {
  const merged: Run[] = [];
  for (const run of runs) {
    if (!run.text) continue;
    const last = merged[merged.length - 1];
    if (last && sameLook(last, run)) last.text += run.text;
    else merged.push({ ...run });
  }
  return merged.map((run) => ({
    text: run.text,
    ...(run.bold ? { bold: true } : {}),
    ...(run.italic ? { italic: true } : {}),
    ...(run.underline ? { underline: true } : {}),
    ...(run.color ? { color: run.color } : {}),
  }));
}

/** The runs `text` prints as. */
export function parseRich(text: string): Run[] {
  const out: Run[] = [];
  parseInto(text, { text: '' }, out);
  return mergeRuns(out);
}

/** `text` as printed, without markup. */
export function plainText(text: string): string {
  return parseRich(text)
    .map((run) => run.text)
    .join('');
}

const SPECIAL = /[\\*[\]{}$]/g;
const escapeAll = (text: string) => text.replace(SPECIAL, '\\$&');

type Mode = 'minimal' | 'escaped' | 'isolated';

function serialize(runs: Run[], mode: Mode): string {
  const text = (value: string) =>
    mode === 'minimal' ? value : escapeAll(value);
  // Outermost first: bracket (underline, color), bold, italic.
  const bracketKey = (run: Run) =>
    run.underline || run.color
      ? `${run.underline ? '.underline' : ''}|${run.color ?? ''}`
      : '';
  function emit(group: Run[], level: number): string {
    if (level === 3) return group.map((run) => text(run.text)).join('');
    const key =
      level === 0
        ? bracketKey
        : level === 1
          ? (run: Run) => (run.bold ? 'b' : '')
          : (run: Run) => (run.italic ? 'i' : '');
    let out = '';
    for (let i = 0; i < group.length;) {
      const value = key(group[i]);
      let j = i;
      while (j < group.length && key(group[j]) === value) j += 1;
      const inner = emit(group.slice(i, j), level + 1);
      i = j;
      if (!value) {
        out += inner;
        continue;
      }
      if (level === 0) {
        const first = group[i - 1];
        const attrs = [
          first.underline ? '.underline' : '',
          first.color ? `color=${first.color}` : '',
        ]
          .filter(Boolean)
          .join(' ');
        out += `[${inner}]{${attrs}}`;
        continue;
      }
      const marker = level === 1 ? '**' : '*';
      // Spaces at the edges stay outside so the marker can open and close.
      const lead = /^\s*/.exec(inner)![0];
      const trail = /\s*$/.exec(inner.slice(lead.length))![0];
      const body = inner.slice(lead.length, inner.length - trail.length);
      if (!body) {
        out += inner;
        continue;
      }
      const wrapped = `${marker}${body}${marker}`;
      // Marks next to letters or stars would not open or close: fence them.
      out +=
        lead +
        (mode === 'isolated' && !group[0].color && !group[0].underline
          ? `[${wrapped}]{color=black}`
          : wrapped) +
        trail;
    }
    return out;
  }
  return emit(mergeRuns(runs), 0);
}

/** Canonical markup for `runs`; parsing it gives the same runs back. */
export function runsToMarkup(runs: Run[]): string {
  const merged = mergeRuns(runs);
  // Spaces at the edge of a mark move outside it, so compare the looks of
  // the visible characters only.
  const looks = (list: Run[]) =>
    list.flatMap((run) =>
      Array.from(run.text, (char) =>
        /\s/u.test(char)
          ? char
          : `${char}${run.bold ? 'b' : ''}${run.italic ? 'i' : ''}${run.underline ? 'u' : ''}${run.color ?? ''}`
      )
    );
  const expected = JSON.stringify(looks(merged));
  const same = (markup: string) =>
    JSON.stringify(looks(parseRich(markup))) === expected;
  for (const mode of ['minimal', 'escaped', 'isolated'] as const) {
    const markup = serialize(merged, mode);
    if (same(markup)) return markup;
  }
  return serialize(merged, 'isolated');
}

// Editor DOM <-> runs

const numericWeight = (value: string) => Number.parseInt(value, 10);

function lookOf(element: HTMLElement, look: Run): Run {
  const next = { ...look };
  const tag = element.tagName.toLowerCase();
  if (tag === 'b' || tag === 'strong') next.bold = true;
  if (tag === 'i' || tag === 'em') next.italic = true;
  if (tag === 'u') next.underline = true;
  const color = element.getAttribute('data-color');
  if (color !== null) next.color = isColor(color) ? color : null;
  const { fontWeight, fontStyle, textDecorationLine, textDecoration } =
    element.style;
  if (fontWeight === 'bold' || numericWeight(fontWeight) >= 600)
    next.bold = true;
  if (fontStyle === 'italic') next.italic = true;
  if ((textDecorationLine || textDecoration).includes('underline'))
    next.underline = true;
  return next;
}

/** The runs an editor's DOM shows. Only bold, italic, underline and the
 * named colors survive; line breaks and non-breaking spaces become spaces. */
export function domToRuns(root: Node): Run[] {
  const out: Run[] = [];
  function walk(node: Node, look: Run) {
    if (node.nodeType === 3) {
      const text = (node.textContent ?? '')
        .replace(/ /g, ' ')
        .replace(/\s*[\r\n]+\s*/g, ' ');
      if (text) out.push({ ...look, text });
      return;
    }
    if (node.nodeType !== 1) return;
    const element = node as HTMLElement;
    if (element.tagName === 'BR') {
      out.push({ ...look, text: ' ' });
      return;
    }
    const next = lookOf(element, look);
    for (const child of Array.from(element.childNodes)) walk(child, next);
  }
  for (const child of Array.from(root.childNodes)) walk(child, { text: '' });
  return mergeRuns(out);
}

/** Fill `root` with the elements for `runs`. */
export function runsToDom(runs: Run[], root: HTMLElement) {
  const doc = root.ownerDocument;
  root.replaceChildren();
  for (const run of runs) {
    let node: Node = doc.createTextNode(run.text);
    const wrap = (tag: string, color?: RichColor) => {
      const element = doc.createElement(tag);
      if (color) {
        element.setAttribute('data-color', color);
        element.style.color = RICH_COLOR_CSS[color];
      }
      element.appendChild(node);
      node = element;
    };
    if (run.italic) wrap('em');
    if (run.bold) wrap('strong');
    if (run.underline) wrap('u');
    if (run.color) wrap('span', run.color);
    root.appendChild(node);
  }
}

/** Markup in, runs in the DOM. */
export const markupToDom = (markup: string, root: HTMLElement) =>
  runsToDom(parseRich(markup), root);
/** The markup an editor's DOM shows. */
export const domToMarkup = (root: Node) => runsToMarkup(domToRuns(root));
