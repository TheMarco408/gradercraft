/** How a stored reading is labelled by where it came from. */
export function readingLabel(
  source: string | null | undefined,
  provider: string | null | undefined
) {
  if (source === 'tesseract') return 'rough reading';
  if (source === 'marked_choice' || source === 'marked-choice')
    return 'read from the circled choice';
  if (source === 'vision-model' && provider === 'agent')
    return 'read by your assistant';
  return null;
}
