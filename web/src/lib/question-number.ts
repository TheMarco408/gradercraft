/**
 * How a question's id is shown to people. The answer key names questions
 * "q1", "q1a"; a teacher reads "1", "1a".
 */

/** "q1a" becomes "1a". An id that is not q and a number stays as it is. */
export function questionNumber(id: string) {
  return id.replace(/^q(?=\d)/i, '');
}
