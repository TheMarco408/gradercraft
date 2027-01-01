/** Working with the points of a rubric being edited. */
import type { QuestionEdit } from '@/api/queries';

type Item = QuestionEdit['rubric'][number];

/** Whatever a rubric item is written as, its points and what is inside it. */
type Scored<T> = {
  points_delta?: number | null;
  /** A named group of criteria; it never has points of its own. */
  group?: boolean;
  subitems?: T[];
};

/** The criteria under an item, those of its groups included, in order. */
export function criteriaOf<T extends Scored<T>>(items: readonly T[]): T[] {
  return items.flatMap((item) =>
    item.group || item.subitems?.length
      ? criteriaOf(item.subitems ?? [])
      : [item]
  );
}

/** The items with `change` made to each criterion, inside groups too. */
export function changeCriteria<T extends Scored<T>>(
  items: readonly T[],
  change: (criterion: T) => T
): T[] {
  return items.map((item) =>
    item.group || item.subitems?.length
      ? { ...item, subitems: changeCriteria(item.subitems ?? [], change) }
      : change(item)
  );
}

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
      const count = criteriaOf(item.subitems).length;
      return {
        ...item,
        points_delta: null,
        subitems: changeCriteria(item.subitems, (child) => ({
          ...child,
          points_delta:
            previous > 0
              ? scale(child.points_delta ?? 0)
              : Math.round((target / count) * 100) / 100,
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
