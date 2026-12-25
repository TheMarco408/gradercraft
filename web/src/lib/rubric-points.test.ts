import { expect, it } from 'vitest';
import { criteriaOf, rescaleRubric } from './rubric-points';

it('scales each criterion on its own, even past the points', () => {
  const rubric = [
    { label: 'Correct', points_delta: 0, subitems: [] },
    {
      label: 'Partially Correct',
      points_delta: null,
      subitems: [
        { label: 'a', points_delta: -3, subitems: [] },
        { label: 'b', points_delta: -3, subitems: [] },
        { label: 'c', points_delta: -3, subitems: [] },
      ],
    },
    { label: 'Incorrect', points_delta: -5, subitems: [] },
  ];

  const [, partial, incorrect] = rescaleRubric(rubric, 5, 10);

  expect(partial.subitems?.map((each) => each.points_delta)).toEqual([
    -6, -6, -6,
  ]);
  expect(incorrect.points_delta).toBe(-10);
});

it('scales the criteria inside a group and shares points out among all of them', () => {
  const rubric = [
    {
      label: 'Partially Correct',
      points_delta: null,
      subitems: [
        {
          label: 'Syntax',
          group: true,
          pick_one: true,
          points_delta: null,
          subitems: [
            { label: 'a', points_delta: -1, subitems: [] },
            { label: 'b', points_delta: -2, subitems: [] },
          ],
        },
        { label: 'c', points_delta: -3, subitems: [] },
      ],
    },
  ];
  const points = (previous: number) => {
    const next = rescaleRubric(rubric, previous, 6);
    expect(next[0].subitems?.[0]).toMatchObject({
      label: 'Syntax',
      group: true,
      pick_one: true,
      points_delta: null,
    });
    return criteriaOf(next).map((item) => item.points_delta);
  };
  expect(points(3)).toEqual([-2, -4, -6]);
  expect(points(0)).toEqual([-2, -2, -2]);
});
