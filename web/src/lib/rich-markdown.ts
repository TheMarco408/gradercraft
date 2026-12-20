import {
  RICH_COLORS,
  attributes,
  bracketEnd,
  mathEnd,
  type RichColor,
} from './rich-text';

const PREFIX = '#gc-format';

/**
 * Show `[text]{.underline color=red}` in a Markdown renderer: each known
 * bracket becomes a link to `#gc-format-underline-red`, which the renderer
 * draws as a styled span (see `formatLinkLook`). `**` and `*` already render
 * as Markdown. Code, math, escapes and unknown brackets are left alone.
 */
export function formatToLinks(text: string): string {
  if (!text.includes(']{')) return text;
  let out = '';
  let i = 0;
  while (i < text.length) {
    const char = text[i];
    if (char === '\\') {
      out += text.slice(i, i + 2);
      i += 2;
      continue;
    }
    if (char === '`') {
      const run = /^`+/.exec(text.slice(i))![0];
      const close = text.indexOf(run, i + run.length);
      const end = close === -1 ? text.length : close + run.length;
      out += text.slice(i, end);
      i = end;
      continue;
    }
    if (char === '$') {
      const end = mathEnd(text, i);
      if (end !== null) {
        out += text.slice(i, end + 1);
        i = end + 1;
        continue;
      }
    }
    if (char === '[') {
      const end = bracketEnd(text, i);
      if (end !== null && text[end + 1] === '{') {
        const attrEnd = text.indexOf('}', end + 2);
        const look =
          attrEnd === -1 ? null : attributes(text.slice(end + 2, attrEnd));
        if (look) {
          const tokens = [look.underline ? 'underline' : '', look.color ?? '']
            .filter(Boolean)
            .join('-');
          out += `[${formatToLinks(text.slice(i + 1, end))}](${PREFIX}-${tokens})`;
          i = attrEnd + 1;
          continue;
        }
      }
    }
    out += char;
    i += 1;
  }
  return out;
}

/** The look a `formatToLinks` link stands for, or null for a real link. */
export function formatLinkLook(
  href: string | undefined
): { underline: boolean; color?: RichColor } | null {
  if (!href?.startsWith(`${PREFIX}-`)) return null;
  const tokens = href.slice(PREFIX.length + 1).split('-');
  const color = tokens.find((token): token is RichColor =>
    (RICH_COLORS as readonly string[]).includes(token)
  );
  return { underline: tokens.includes('underline'), color };
}
