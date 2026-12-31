import {
  areHotkeysEqual,
  detectPlatform,
  matchesKeyboardEvent,
  formatForDisplay,
  normalizeHotkey,
  parseHotkey,
  validateHotkey,
  type HotkeyChord,
} from '@tanstack/react-hotkeys';

const rubricShortcuts = {
  rubric1: { label: 'Rubric item 1', key: '1' },
  rubric2: { label: 'Rubric item 2', key: '2' },
  rubric3: { label: 'Rubric item 3', key: '3' },
  rubric4: { label: 'Rubric item 4', key: '4' },
  rubric5: { label: 'Rubric item 5', key: '5' },
  rubric6: { label: 'Rubric item 6', key: '6' },
  rubric7: { label: 'Rubric item 7', key: '7' },
  rubric8: { label: 'Rubric item 8', key: '8' },
  rubric9: { label: 'Rubric item 9', key: '9' },
  rubric10: { label: 'Rubric item 10', key: '0' },
} as const;

export const rubricActions = Object.keys(
  rubricShortcuts
) as (keyof typeof rubricShortcuts)[];

/** Alt (Option on a Mac) + number: choose that rubric item, save, and go to
 * the next ungraded response, in this question or the next. Works while typing feedback, so a grader can
 * write a comment and finish the answer in one press. Matched by the key's
 * position, so Option+1 counts even though it types "¡" on a Mac. */
const rubricNextShortcuts = {
  rubricNext1: { label: 'Rubric item 1, save and next', key: 'Alt+1' },
  rubricNext2: { label: 'Rubric item 2, save and next', key: 'Alt+2' },
  rubricNext3: { label: 'Rubric item 3, save and next', key: 'Alt+3' },
  rubricNext4: { label: 'Rubric item 4, save and next', key: 'Alt+4' },
  rubricNext5: { label: 'Rubric item 5, save and next', key: 'Alt+5' },
  rubricNext6: { label: 'Rubric item 6, save and next', key: 'Alt+6' },
  rubricNext7: { label: 'Rubric item 7, save and next', key: 'Alt+7' },
  rubricNext8: { label: 'Rubric item 8, save and next', key: 'Alt+8' },
  rubricNext9: { label: 'Rubric item 9, save and next', key: 'Alt+9' },
  rubricNext10: { label: 'Rubric item 10, save and next', key: 'Alt+0' },
} as const;

export const rubricNextActions = Object.keys(
  rubricNextShortcuts
) as (keyof typeof rubricNextShortcuts)[];

export const gradingActions = {
  previousSubmission: {
    label: 'Previous submission',
    key: 'ArrowLeft',
  },
  nextSubmission: {
    label: 'Next submission',
    key: 'ArrowRight',
  },
  previousQuestion: {
    label: 'Previous question',
    key: 'Shift+ArrowLeft',
  },
  nextQuestion: {
    label: 'Next question',
    key: 'Shift+ArrowRight',
  },
  nextUngraded: {
    label: 'Next ungraded response',
    key: 'Z',
  },
  saveAndNext: {
    label: 'Save and next ungraded',
    key: 'Mod+Enter',
  },
  focusScore: { label: 'Focus score', key: 'S' },
  focusFeedback: { label: 'Write feedback', key: 'C' },
  save: { label: 'Save now', key: 'Mod+S' },
  clearGrade: { label: 'Clear grade', key: null },
  zoomIn: { label: 'Zoom in', key: normalizeHotkey('Shift+=') },
  zoomOut: { label: 'Zoom out', key: '-' },
  fitImage: { label: 'Fit image', key: 'Shift+0' },
  rotateImage: { label: 'Rotate image', key: 'Shift+R' },
  switchLayout: { label: 'Switch layout', key: 'V' },
  switchView: { label: 'Answer / full paper', key: 'P' },
  // The `?` character, so it works on any layout; `Shift+/` is the Slash
  // key only. A saved `Shift+/` still works on US layouts.
  showShortcuts: { label: 'Show shortcuts', key: normalizeHotkey('?') },
  ...rubricShortcuts,
  ...rubricNextShortcuts,
  // Each shortcut is one key combination, never a sequence of presses such
  // as G then G, so parsing one always gives a single chord.
} as const satisfies Record<string, { label: string; key: HotkeyChord | null }>;

export type GradingAction = keyof typeof gradingActions;

/** The grading shortcuts in the order the shortcuts sheet and the Help page list them. */
export const gradingShortcutRows: {
  label: string;
  actions: GradingAction[];
}[] = [
  {
    label: 'Previous / next submission',
    actions: ['previousSubmission', 'nextSubmission'],
  },
  {
    label: 'Previous / next question',
    actions: ['previousQuestion', 'nextQuestion'],
  },
  { label: 'Next ungraded response', actions: ['nextUngraded'] },
  { label: 'Focus score', actions: ['focusScore'] },
  { label: 'Write feedback', actions: ['focusFeedback'] },
  { label: 'Save now', actions: ['save'] },
  { label: 'Save and next ungraded', actions: ['saveAndNext'] },
  { label: 'Clear grade', actions: ['clearGrade'] },
  { label: 'Zoom in / out', actions: ['zoomIn', 'zoomOut'] },
  { label: 'Fit image', actions: ['fitImage'] },
  { label: 'Rotate image', actions: ['rotateImage'] },
  { label: 'Switch layout', actions: ['switchLayout'] },
  { label: 'Answer / full paper', actions: ['switchView'] },
  { label: 'Show shortcuts', actions: ['showShortcuts'] },
];

/** Actions that still run while the cursor is in a text box (the feedback
 * comment), when their key has Ctrl, ⌘ or Alt so it cannot be typing. */
export function worksWhileTyping(action: GradingAction, key: HotkeyChord) {
  const parsed = parseHotkey(key);
  if (action === 'save' || action === 'saveAndNext')
    return parsed.ctrl || parsed.meta;
  if ((rubricNextActions as GradingAction[]).includes(action))
    return parsed.ctrl || parsed.meta || parsed.alt;
  return false;
}

export type GradingBindings = Partial<
  Record<GradingAction, HotkeyChord | null>
>;
const gradingActionIds = Object.keys(gradingActions) as GradingAction[];

export function gradingKey(action: GradingAction, bindings: GradingBindings) {
  return bindings[action] === undefined
    ? gradingActions[action].key
    : bindings[action];
}

export function shortcutLabel(key: HotkeyChord | null) {
  if (key === null) return '';
  if (key === normalizeHotkey('Shift+/')) return '?';
  if (key === normalizeHotkey('Shift+=')) return '+';
  return formatForDisplay(key);
}

const browserKeys = {
  primary: 'A C V X Z Y F G L N T W R P Q O H J D = - 0'.split(' '),
  mac: ['M', ',', '[', ']', 'ArrowLeft', 'ArrowRight'],
  alt: ['ArrowLeft', 'ArrowRight', 'F4'],
  always: ['F1', 'F3', 'F5', 'F6', 'F7', 'F11', 'F12'],
};

/** The keys with a name, rather than a character, that a shortcut may use.
 * Enter to Escape are listed so `keyError` can give its more exact reason. */
const namedKeys = new Set(
  (
    'ArrowLeft ArrowRight ArrowUp ArrowDown Home End PageUp PageDown Insert ' +
    'Enter Space Backspace Delete Tab Escape'
  ).split(' ')
);

/** Whether a keyboard has this key: one character, F1 to F24, or a name in
 * `namedKeys`. The hotkeys library accepts any capitalized word, so a saved
 * shortcut such as `Teleport`, which no key press matches, would be kept. */
function isRealKey(key: string) {
  // Spread counts characters, so one outside the basic Unicode range is one.
  return (
    [...key].length === 1 ||
    /^F([1-9]|1\d|2[0-4])$/.test(key) ||
    namedKeys.has(key)
  );
}

/** Why a key cannot be a grading shortcut, or undefined when it can. */
function keyError(key: string, event?: KeyboardEvent) {
  const validation = validateHotkey(key);
  const parsed = parseHotkey(key);
  if (
    !validation.valid ||
    validation.warnings.length ||
    parsed.key === undefined ||
    !isRealKey(parsed.key)
  )
    return 'Choose a letter, number, arrow, or function key, with optional modifiers.';
  if (
    ['Tab', 'Escape'].includes(parsed.key) ||
    (!parsed.ctrl &&
      !parsed.meta &&
      !parsed.alt &&
      ['Enter', 'Space', 'Backspace', 'Delete'].includes(parsed.key))
  )
    return 'This key is used to move between or activate controls. Choose another shortcut.';
  if (areHotkeysEqual(normalizeHotkey(key), 'Mod+B'))
    return 'This shortcut toggles the sidebar. Choose another shortcut.';
  // A recorded character such as `)` leaves out the Shift that typed it, so
  // the browser keys are compared with the Shift of the key press itself:
  // Ctrl+Shift+0 types `)` and must still count as Ctrl+Shift+0.
  const matchesKey = (key: string) =>
    parsed.key === key ||
    (event !== undefined &&
      matchesKeyboardEvent(event, {
        ...parsed,
        shift: parsed.shift || event.shiftKey,
        modifiers:
          parsed.shift || !event.shiftKey
            ? parsed.modifiers
            : [...parsed.modifiers, 'Shift'],
        key,
      }));
  const mac = detectPlatform() === 'mac';
  if (
    browserKeys.always.some(matchesKey) ||
    ((mac ? parsed.meta : parsed.ctrl) &&
      browserKeys.primary.some(matchesKey)) ||
    (mac
      ? parsed.meta && browserKeys.mac.some(matchesKey)
      : parsed.meta || (parsed.alt && browserKeys.alt.some(matchesKey)))
  )
    return 'This shortcut is used by the browser or system. Choose another shortcut.';
}

function conflictingAction(
  action: GradingAction,
  key: HotkeyChord,
  bindings: GradingBindings,
  event?: KeyboardEvent
) {
  return gradingActionIds.find((id) => {
    const other = gradingKey(id, bindings);
    return (
      id !== action &&
      other !== null &&
      (areHotkeysEqual(other, key) ||
        (event !== undefined && matchesKeyboardEvent(event, other)))
    );
  });
}

export function shortcutError(
  action: GradingAction,
  key: HotkeyChord | null,
  bindings: GradingBindings,
  event?: KeyboardEvent
) {
  if (key === null) return undefined;
  const error = keyError(key, event);
  if (error) return error;
  const conflict = conflictingAction(action, key, bindings, event);
  return conflict
    ? `Already used for ${gradingActions[conflict].label.toLowerCase()}. Change or remove that shortcut first.`
    : undefined;
}

export function parseGradingBindings(
  value: string
): GradingBindings | undefined {
  const parsed: unknown = JSON.parse(value);
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed))
    return undefined;
  const bindings: GradingBindings = {};
  for (const action of gradingActionIds) {
    if (!(action in parsed)) continue;
    const key: unknown = Reflect.get(parsed, action);
    if (key === null) bindings[action] = null;
    else if (typeof key === 'string' && !keyError(key)) {
      bindings[action] = normalizeHotkey(key);
    } else return undefined;
  }
  if (
    gradingActionIds.some((action) => {
      const key = gradingKey(action, bindings);
      return key !== null && conflictingAction(action, key, bindings);
    })
  )
    return undefined;
  return bindings;
}
