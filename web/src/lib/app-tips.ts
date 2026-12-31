/**
 * The tips on the start-up page. Shortcut tips take their keys from the
 * grading shortcuts, so they show the keys this person really uses; feature
 * tips reuse the Help page's topics, so the two never disagree.
 */
import { normalizeHotkey } from '@tanstack/react-hotkeys';
import {
  gradingKey,
  shortcutLabel,
  type GradingAction,
  type GradingBindings,
} from './grading-shortcuts';
import { helpTopics } from './help-topics';

export type AppTip = {
  id: string;
  title: string;
  text: string;
  /** The key to press, as it is written on this computer's keyboard. */
  keyLabel?: string;
  /** Where to find a feature, as the person would click to it. */
  where?: string;
};

/** Tips about a key on the Grade page. */
const gradingTips: { action: GradingAction; title: string; text: string }[] = [
  {
    action: 'saveAndNext',
    title: 'Save and move on in one press',
    text: 'On Grade, this saves the score and opens the next ungraded answer.',
  },
  {
    action: 'rubricNext1',
    title: 'Grade an answer with one key',
    text: 'On Grade, this picks the first rubric item, saves, and goes to the next ungraded answer. It works while you type feedback too.',
  },
  {
    action: 'nextUngraded',
    title: 'Jump to what is left',
    text: 'On Grade, this opens the next response that still needs a grade.',
  },
  {
    action: 'switchLayout',
    title: 'Give handwriting more room',
    text: 'On Grade, this puts the student response across the bottom half. Press it again to go back.',
  },
  {
    action: 'switchView',
    title: 'See the whole paper',
    text: 'On Grade, this shows all of the student’s pages instead of the answer alone. Press it again to go back.',
  },
  {
    action: 'focusFeedback',
    title: 'Write feedback without the mouse',
    text: 'On Grade, this puts the cursor in the feedback box.',
  },
  {
    action: 'rotateImage',
    title: 'Scanned sideways?',
    text: 'On Grade, this turns the answer picture.',
  },
  {
    action: 'showShortcuts',
    title: 'See every grading key',
    text: 'On Grade, this lists all the shortcuts. You can change them there.',
  },
];

/** Help topics that also make a good tip: short, and easy to miss. */
const featuredTopics = [
  'anonymous',
  'review',
  'balance-points',
  'next-term',
  'course-copy',
  'feedback-pdfs',
  'canvas-export',
  'statistics',
  'dark-mode',
];

/** Every tip that is true for this person: a shortcut they removed, or all
 * grading shortcuts when those are turned off, gives no tip. */
export function appTips(
  bindings: GradingBindings,
  gradingShortcuts: boolean
): AppTip[] {
  const keys = gradingTips.flatMap(({ action, title, text }) => {
    const key = gradingKey(action, bindings);
    return gradingShortcuts && key !== null
      ? [{ id: action, title, text, keyLabel: shortcutLabel(key) }]
      : [];
  });
  const features = helpTopics
    .filter((topic) => featuredTopics.includes(topic.id))
    .map(({ id, title, description, where }) => ({
      id,
      title,
      text: description,
      where,
    }));
  return [
    ...keys,
    {
      id: 'help',
      title: 'Help is one key away',
      text: 'Press this on any page to search every feature. On Grade it lists the grading keys.',
      keyLabel: shortcutLabel(normalizeHotkey('?')),
    },
    {
      id: 'sidebar',
      title: 'Make more room',
      text: 'This folds the sidebar away inside a course, and brings it back.',
      keyLabel: shortcutLabel(normalizeHotkey('Mod+B')),
    },
    ...features,
  ];
}

/** A tip chosen at random, never the one just shown when there is another. */
export function randomTip(tips: AppTip[], lastId?: string): AppTip {
  const others = tips.filter((tip) => tip.id !== lastId);
  const choices = others.length ? others : tips;
  return choices[Math.floor(Math.random() * choices.length)];
}
