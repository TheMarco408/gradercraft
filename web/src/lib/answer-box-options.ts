import type { AnswerBoxes } from '@/api/assignment-styles';

/** The choices an assignment style offers for its answer boxes, with the text
 * each prints (kept in step with `pdf/generate/answer_boxes.rs` in `gradercraft-core`). */
export const LABEL_OPTIONS: {
  value: AnswerBoxes['label'];
  label: string;
}[] = [
  { value: 'standard', label: '1.  (10 pts)' },
  { value: 'problem', label: 'Problem 1  [10 points]' },
  { value: 'question', label: 'Question 1  (10 points)' },
];

export const SPACE_OPTIONS: {
  value: AnswerBoxes['space'];
  label: string;
  hint: string;
}[] = [
  { value: 'blank', label: 'Blank', hint: 'Empty space' },
  { value: 'lined', label: 'Lined', hint: 'Ruled lines, for writing' },
  { value: 'grid', label: 'Grid', hint: 'Squares, for math and drawings' },
];

export const STANDARD_BOXES: AnswerBoxes = {
  label: 'standard',
  space: 'blank',
  border: false,
};

export function questionLabel(
  number: number,
  points: number,
  label: AnswerBoxes['label']
) {
  const unit = points === 1 ? 'point' : 'points';
  if (label === 'problem') return `Problem ${number}  [${points} ${unit}]`;
  if (label === 'question') return `Question ${number}  (${points} ${unit})`;
  return `${number}.  (${points} pts)`;
}

/** A few words for a style list: "From your assignment · Problem labels · Lined · Border". */
export function describeStyle(style: {
  header: unknown;
  built_header?: unknown;
  boxes: AnswerBoxes;
}) {
  const parts = [
    style.built_header
      ? 'Built header'
      : style.header
        ? 'From your assignment'
        : 'Standard header',
  ];
  if (style.boxes.label !== 'standard')
    parts.push(
      style.boxes.label === 'problem' ? 'Problem labels' : 'Question labels'
    );
  if (style.boxes.space !== 'blank')
    parts.push(style.boxes.space === 'lined' ? 'Lined' : 'Grid');
  if (style.boxes.border) parts.push('Border');
  return parts.join(' · ');
}
