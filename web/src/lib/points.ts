/** Whole or half points, as the answer key allows (`qa/points.rs` in `gradercraft-core`). */
export const POINT_STEP = 0.5;

/** Whether `value` may be a question's points: zero or more, in half points. */
export function isWholeOrHalf(value: number): boolean {
  return (
    Number.isFinite(value) &&
    value >= 0 &&
    Number.isSafeInteger(value / POINT_STEP)
  );
}
