/** Details a teacher can put in header text, with their plain names. */
export const HEADER_TOKENS = [
  { token: '{title}', label: 'Assignment title' },
  { token: '{version}', label: 'Version' },
  { token: '{date}', label: 'Date' },
  { token: '{time_limit}', label: 'Time limit' },
  { token: '{total_points}', label: 'Total points' },
  { token: '{question_count}', label: 'Number of questions' },
] as const;

export const HEADER_COLORS = [
  'black',
  'gray',
  'red',
  'blue',
  'green',
  'purple',
  'orange',
] as const;

export const HEADER_SIZES = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24] as const;

export type TextEdit = { value: string; start: number; end: number };

/** Replace the selection (or insert at the cursor) with `text`. */
export function insertText(
  value: string,
  start: number,
  end: number,
  text: string
): TextEdit {
  const caret = start + text.length;
  return {
    value: value.slice(0, start) + text + value.slice(end),
    start: caret,
    end: caret,
  };
}

export type Format = 'bold' | 'italic' | 'underline' | `color:${string}`;

/** Wrap the selection in the markup for `format`. The selection stays selected. */
export function wrapSelection(
  value: string,
  start: number,
  end: number,
  format: Format
): TextEdit {
  const selected = value.slice(start, end) || 'text';
  let open = '';
  let close = '';
  if (format === 'bold') [open, close] = ['**', '**'];
  else if (format === 'italic') [open, close] = ['*', '*'];
  else if (format === 'underline') [open, close] = ['[', ']{.underline}'];
  else [open, close] = ['[', `]{color=${format.slice(6)}}`];
  const from = start + open.length;
  return {
    value: value.slice(0, start) + open + selected + close + value.slice(end),
    start: from,
    end: from + selected.length,
  };
}
