import type { QuestionEdit } from '@/api/queries';

type Item = QuestionEdit['rubric'][number];

/** Preserve relative credit when changing the maximum; bonus values stay fixed. */
export function rescaleRubric(
  rubric: Item[],
  previous: number,
  points: number,
  positive = rubric.some(
    (item) => item.label === 'Correct' && (item.points_delta ?? 0) > 0
  )
): Item[] {
  const scale = (value: number) =>
    previous > 0 ? Math.round(((value * points) / previous) * 100) / 100 : 0;
  return rubric.map((item) => {
    if (item.label === 'Bonus') return item;
    if (item.label === 'Correct')
      return { ...item, points_delta: positive ? points : 0 };
    if (item.label === 'Incorrect')
      return { ...item, points_delta: positive ? 0 : -points };
    if (item.subitems?.length) {
      // Each criterion keeps its own share; they need not add up to the
      // points, so no remainder is pushed onto the last one.
      const target = positive ? points : -points;
      return {
        ...item,
        points_delta: null,
        subitems: item.subitems.map((child, _index, children) => ({
          ...child,
          points_delta:
            previous > 0
              ? scale(child.points_delta ?? 0)
              : Math.round((target / children.length) * 100) / 100,
        })),
      };
    }
    return {
      ...item,
      points_delta:
        item.points_delta == null
          ? null
          : previous > 0
            ? scale(item.points_delta)
            : -points / 2,
    };
  });
}
