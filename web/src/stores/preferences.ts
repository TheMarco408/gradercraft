import { create } from 'zustand';
import {
  parseGradingBindings,
  type GradingBindings,
} from '@/lib/grading-shortcuts';

export type Preferences = {
  anonymousGrading: boolean;
  encryptCourseCopies: boolean;
  gradingShortcuts: boolean;
  gradingStart: GradingStart;
  gradingLayout: GradingLayout;
  gradingView: GradingView;
  /** Split layout: the question's share of the width, in percent. */
  gradingSplitColumn: number;
  /** Split layout: the top half's share of the height, in percent. */
  gradingSplitRow: number;
  /** Side layout: the width of the grading panel, in pixels. */
  gradingSideWidth: number;
  gradingBindings: GradingBindings;
  editorWidth: number;
  /** Outline, side by side: the questions' share of the width, in percent. */
  outlineQuestionsWidth: number;
  editorMode: 'visual' | 'markdown';
  sidebarWidth: number;
  sidebarExpanded: boolean;
  pdfAction: 'download' | 'open';
  rosterNameOrder: 'last' | 'first';
  theme: 'dark' | 'light' | 'system';
  accent: Accent;
  highContrast: boolean;
  interfaceStyle: InterfaceStyle;
  /** Open on the courses instead of the start-up page. */
  skipStartPage: boolean;
  /** Ask GitHub about new versions without being told to. */
  checkForUpdates: boolean;
};

/** Where Grade opens: the first question, or the first ungraded answer. */
export const gradingStarts = ['first', 'ungraded'] as const;
export type GradingStart = (typeof gradingStarts)[number];

/** How Grade arranges a wide screen: `side` has the rubric beside everything
 * else, `split` has the student response across the bottom half. */
export const gradingLayouts = ['side', 'split'] as const;
export type GradingLayout = (typeof gradingLayouts)[number];

/** What Grade shows of the student's work: the picture cut for the question,
 * or every page of the paper. */
export const gradingViews = ['answer', 'paper'] as const;
export type GradingView = (typeof gradingViews)[number];

/** The main-action color; red and amber never change with it. */
export const accents = ['green', 'blue', 'purple', 'gray'] as const;
export type Accent = (typeof accents)[number];

/** Classic is the plain look; Modern adds color by credit, motion and depth. */
export const interfaceStyles = ['classic', 'modern'] as const;
export type InterfaceStyle = (typeof interfaceStyles)[number];

export const sidebarWidthBounds = { min: 224, max: 400, default: 256 } as const;

/** How far the borders between the parts of the Grade page can be moved. */
export const gradingPaneBounds = {
  gradingSplitColumn: { min: 25, max: 75, default: 50 },
  gradingSplitRow: { min: 20, max: 80, default: 50 },
  gradingSideWidth: { min: 320, max: 800, default: 416 },
} as const;

/** How far the Outline page's divider can be moved: both sides stay usable. */
export const outlineQuestionsBounds = {
  min: 20,
  max: 65,
  default: 38,
} as const;

type Definition<T> = {
  storageKey: string;
  defaultValue: T;
  parse: (value: string) => T | undefined;
  serialize: (value: T) => string;
};

/** A pane size, kept in this browser; one outside its bounds is ignored. */
function paneSize(
  storageKey: string,
  bounds: { min: number; max: number; default: number }
): Definition<number> {
  return {
    storageKey,
    defaultValue: bounds.default,
    parse: (value) => {
      const size = Number(value);
      return size >= bounds.min && size <= bounds.max ? size : undefined;
    },
    serialize: String,
  };
}

const definitions: { [K in keyof Preferences]: Definition<Preferences[K]> } = {
  anonymousGrading: {
    storageKey: 'gradercraft.anonymous-grading',
    defaultValue: false,
    parse: (value) =>
      value === 'true' ? true : value === 'false' ? false : undefined,
    serialize: String,
  },
  // Course copies are encrypted unless this is turned off.
  encryptCourseCopies: {
    storageKey: 'gradercraft.encrypt-course-copies',
    defaultValue: true,
    parse: (value) =>
      value === 'true' ? true : value === 'false' ? false : undefined,
    serialize: String,
  },
  gradingBindings: {
    storageKey: 'gradercraft.grading-bindings',
    defaultValue: {},
    parse: parseGradingBindings,
    serialize: JSON.stringify,
  },
  gradingShortcuts: {
    storageKey: 'gradercraft.grading-shortcuts',
    defaultValue: true,
    parse: (value) =>
      value === 'true' ? true : value === 'false' ? false : undefined,
    serialize: String,
  },
  gradingStart: {
    storageKey: 'gradercraft.grading-start',
    defaultValue: 'first',
    parse: (value) =>
      value === 'first' || value === 'ungraded' ? value : undefined,
    serialize: (value) => value,
  },
  gradingLayout: {
    storageKey: 'gradercraft.grading-layout',
    defaultValue: 'side',
    parse: (value) =>
      value === 'side' || value === 'split' ? value : undefined,
    serialize: (value) => value,
  },
  gradingView: {
    storageKey: 'gradercraft.grading-view',
    defaultValue: 'answer',
    parse: (value) =>
      value === 'answer' || value === 'paper' ? value : undefined,
    serialize: (value) => value,
  },
  gradingSplitColumn: paneSize(
    'gradercraft.grading-split-column',
    gradingPaneBounds.gradingSplitColumn
  ),
  gradingSplitRow: paneSize(
    'gradercraft.grading-split-row',
    gradingPaneBounds.gradingSplitRow
  ),
  gradingSideWidth: paneSize(
    'gradercraft.grading-side-width',
    gradingPaneBounds.gradingSideWidth
  ),
  sidebarExpanded: {
    storageKey: 'gradercraft.sidebar-expanded',
    defaultValue: true,
    parse: (value) =>
      value === 'true' ? true : value === 'false' ? false : undefined,
    serialize: String,
  },
  sidebarWidth: {
    storageKey: 'gradercraft.sidebar-width',
    defaultValue: sidebarWidthBounds.default,
    parse: (value) => {
      const width = Number(value);
      return Number.isFinite(width) &&
        width >= sidebarWidthBounds.min &&
        width <= sidebarWidthBounds.max
        ? width
        : undefined;
    },
    serialize: String,
  },
  editorWidth: {
    storageKey: 'gradercraft.assignment-editor-width',
    defaultValue: 50,
    parse: (value) => {
      const width = Number(value);
      return Number.isFinite(width) && width >= 25 && width <= 75
        ? width
        : undefined;
    },
    serialize: String,
  },
  outlineQuestionsWidth: paneSize(
    'gradercraft.outline-questions-width',
    outlineQuestionsBounds
  ),
  editorMode: {
    storageKey: 'gradercraft.assignment-editor-mode',
    defaultValue: 'visual',
    parse: (value) =>
      value === 'visual' || value === 'markdown' ? value : undefined,
    serialize: (value) => value,
  },
  pdfAction: {
    storageKey: 'gradercraft.pdf-action',
    defaultValue: 'download',
    parse: (value) =>
      value === 'open' || value === 'download' ? value : undefined,
    serialize: (value) => value,
  },
  rosterNameOrder: {
    storageKey: 'gradercraft.roster-name-order',
    defaultValue: 'last',
    parse: (value) =>
      value === 'last' || value === 'first' ? value : undefined,
    serialize: (value) => value,
  },
  // index.html reads these three before the page paints: keep the keys in step.
  interfaceStyle: {
    storageKey: 'gradercraft.interface-style',
    defaultValue: 'classic',
    parse: (value) =>
      (interfaceStyles as readonly string[]).includes(value)
        ? (value as InterfaceStyle)
        : undefined,
    serialize: (value) => value,
  },
  accent: {
    storageKey: 'gradercraft.accent',
    defaultValue: 'green',
    parse: (value) =>
      (accents as readonly string[]).includes(value)
        ? (value as Accent)
        : undefined,
    serialize: (value) => value,
  },
  highContrast: {
    storageKey: 'gradercraft.high-contrast',
    defaultValue: false,
    parse: (value) =>
      value === 'true' ? true : value === 'false' ? false : undefined,
    serialize: String,
  },
  skipStartPage: {
    storageKey: 'gradercraft.skip-start-page',
    defaultValue: false,
    parse: (value) =>
      value === 'true' ? true : value === 'false' ? false : undefined,
    serialize: String,
  },
  // Off until chosen: GraderCraft asks the internet nothing on its own.
  checkForUpdates: {
    storageKey: 'gradercraft.check-for-updates',
    defaultValue: false,
    parse: (value) =>
      value === 'true' ? true : value === 'false' ? false : undefined,
    serialize: String,
  },
  theme: {
    storageKey: 'theme',
    defaultValue: 'system',
    parse: (value) =>
      value === 'dark' || value === 'light' || value === 'system'
        ? value
        : undefined,
    serialize: (value) => value,
  },
};

function read<K extends keyof Preferences>(key: K): Preferences[K] {
  const definition = definitions[key];
  try {
    const value = localStorage.getItem(definition.storageKey);
    return value === null
      ? definition.defaultValue
      : (definition.parse(value) ?? definition.defaultValue);
  } catch {
    return definition.defaultValue;
  }
}

function readAll(keys: (keyof Preferences)[]) {
  return Object.fromEntries(keys.map((key) => [key, read(key)]));
}

const keys = Object.keys(definitions) as (keyof Preferences)[];

export const usePreferences = create<Preferences>(
  () => readAll(keys) as Preferences
);

export function setPreference<K extends keyof Preferences>(
  key: K,
  value: NoInfer<Preferences[K]>
) {
  const definition = definitions[key];
  try {
    localStorage.setItem(definition.storageKey, definition.serialize(value));
  } catch {
    // The store still holds the value for this tab.
  }
  usePreferences.setState({ [key]: value });
}

/** Change Grade to its other layout: what the layout shortcut does. */
export function switchGradingLayout() {
  const { gradingLayout } = usePreferences.getState();
  setPreference('gradingLayout', gradingLayout === 'split' ? 'side' : 'split');
}

/** Change between the answer and the full paper: what its shortcut does. */
export function switchGradingView() {
  const { gradingView } = usePreferences.getState();
  setPreference('gradingView', gradingView === 'paper' ? 'answer' : 'paper');
}

// Absent when a component is rendered on the server (tests); defaults apply there.
globalThis.window?.addEventListener('storage', (event) => {
  try {
    if (event.storageArea !== localStorage) return;
  } catch {
    return;
  }
  const changed = keys.filter(
    (key) => event.key === null || event.key === definitions[key].storageKey
  );
  if (changed.length) usePreferences.setState(readAll(changed));
});
