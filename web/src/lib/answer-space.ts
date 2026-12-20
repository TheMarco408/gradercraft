import type { QuestionEdit } from '@/api/queries';

/** The most lines a question may ask for (the server checks the same limit). */
export const MAX_SPACE_LINES = 60;

export type SpaceSetting = NonNullable<QuestionEdit['space']>;

/** Whole lines, from 1 to `MAX_SPACE_LINES`. */
export function clampLines(lines: number): number {
  return Math.min(MAX_SPACE_LINES, Math.max(1, Math.round(lines)));
}

/**
 * The lines a writing space has after its bottom edge moved by `dy`. Every
 * value is a fraction of the page height, as the layout gives them.
 */
export function linesAfterDrag(
  height: number,
  dy: number,
  lineHeight: number
): number {
  return clampLines((height + dy) / lineHeight);
}

/** How a setting reads to a teacher. */
export function describeSpace(space: SpaceSetting | null | undefined): string {
  if (space === 'rest') return 'Rest of the page';
  if (typeof space === 'number')
    return space === 1 ? '1 line' : `${space} lines`;
  return 'Shares the space left';
}
