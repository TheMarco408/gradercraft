/** The start-up page's tips: true for this person, and never twice in a row. */
// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import { appTips, randomTip } from './app-tips';

const ids = (tips: { id: string }[]) => tips.map((tip) => tip.id);

it('shows the keys this person uses', () => {
  const tips = appTips({ switchLayout: 'J', nextUngraded: null }, true);
  expect(tips.find((tip) => tip.id === 'switchLayout')?.keyLabel).toBe('J');
  // A shortcut they removed gives no tip.
  expect(ids(tips)).not.toContain('nextUngraded');
});

it('leaves out grading keys when grading shortcuts are off', () => {
  const tips = ids(appTips({}, false));
  expect(tips).not.toContain('saveAndNext');
  expect(tips).toEqual(expect.arrayContaining(['help', 'anonymous']));
});

it('finds every help topic it features, each tip once', () => {
  const tips = ids(appTips({}, true));
  expect(new Set(tips).size).toBe(tips.length);
  // 7 grading keys, 2 other keys and 9 features.
  expect(tips).toHaveLength(18);
});

it('never repeats the tip just shown', () => {
  const tips = appTips({}, true);
  for (let round = 0; round < 200; round++)
    expect(randomTip(tips, 'help').id).not.toBe('help');
});
