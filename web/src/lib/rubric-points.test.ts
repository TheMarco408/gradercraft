import { expect, it } from 'vitest';
import { rescaleRubric } from './rubric-points';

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
