/**
 * Keeps the text of a new assignment in this browser while it is written, so
 * that leaving Create assignment, reloading or closing the window loses
 * nothing. Only a new assignment has a draft: a saved one lives in the course.
 * The editor (`use-assignment-draft.ts`) feeds the keeper; the Create
 * assignment page offers what was kept.
 *
 * "Local storage" is the small store a browser keeps for each web address. It
 * can be full or switched off, so every use of it here may fail.
 */
import { workspaceBase } from '@/api/client';

/** The layout of the stored record. A record with another number is ignored. */
const FORMAT = 1;

/** The longest typed text can wait, in milliseconds, before it is stored. */
export const KEEP_DELAY = 500;

export type KeptDraft = {
  source: string;
  /** When it was last changed, as an ISO date and time. */
  changedAt: string;
  /** The stored record itself, to notice when another window replaces it. */
  raw: string;
};

/**
 * `empty`: there is nothing worth keeping. `unavailable`: the browser cannot
 * store it. `conflict`: another window stored a newer draft, which is left
 * alone.
 */
export type KeepStatus = 'empty' | 'kept' | 'unavailable' | 'conflict';

/** Where the draft is stored: one per course and per signed-in person, so
 * nobody is offered another person's text. */
export function newAssignmentDraftKey(userId: string | undefined) {
  // Without sign-in there is no id: the one person here is the owner.
  return `gradercraft-new-assignment:${JSON.stringify([workspaceBase, userId ?? 'owner'])}`;
}

/** The stored form of a text kept now. */
function record(source: string) {
  return JSON.stringify({
    format: FORMAT,
    source,
    changedAt: new Date().toISOString(),
  });
}

function parse(raw: string | null): KeptDraft | null {
  if (raw === null) return null;
  try {
    const value: unknown = JSON.parse(raw);
    if (
      typeof value !== 'object' ||
      value === null ||
      !('format' in value) ||
      value.format !== FORMAT ||
      !('source' in value) ||
      typeof value.source !== 'string' ||
      !value.source.trim() ||
      !('changedAt' in value) ||
      typeof value.changedAt !== 'string' ||
      Number.isNaN(Date.parse(value.changedAt))
    )
      return null;
    return { source: value.source, changedAt: value.changedAt, raw };
  } catch {
    return null;
  }
}

/** The stored record as text, or null when there is none or it cannot be read. */
export function readDraftText(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/** The kept draft, or null for none, a damaged one or one of another layout. */
export function readNewAssignmentDraft(key: string) {
  return parse(readDraftText(key));
}

const listeners = new Set<() => void>();

/** Call `listener` when the draft is removed or replaced here, or changed in another
 * window; returns how to stop. */
export function subscribeToDrafts(listener: () => void) {
  listeners.add(listener);
  window.addEventListener('storage', listener);
  return () => {
    listeners.delete(listener);
    window.removeEventListener('storage', listener);
  };
}

/** Delete the kept draft, after the teacher chose to start over. */
export function removeNewAssignmentDraft(key: string) {
  try {
    localStorage.removeItem(key);
  } catch {
    // Storage that cannot be changed cannot be offered from either.
  }
  for (const listener of listeners) listener();
}

/**
 * Keep `source` as the draft, in place of the one the teacher agreed to
 * replace (`replaced`, null for none). `conflict`: another draft was stored
 * since they were asked, and it is left alone.
 */
export function storeNewAssignmentDraft(
  key: string,
  source: string,
  replaced: KeptDraft | null
): Exclude<KeepStatus, 'empty'> {
  // Only a draft that can be offered counts: a damaged one is written over.
  const now = readNewAssignmentDraft(key);
  if (now && now.raw !== replaced?.raw) return 'conflict';
  try {
    localStorage.setItem(key, record(source));
  } catch {
    return 'unavailable';
  }
  for (const listener of listeners) listener();
  return 'kept';
}

/** Writes one editor's text to storage, and says whether it is safe there. */
export class NewAssignmentDraftKeeper {
  /** The text the editor starts with: the continued draft, or nothing. */
  readonly initialSource: string;
  status: KeepStatus;
  private source: string;
  /** The record this window last read or wrote. */
  private seen: string | null;
  /** The blank assignment the Start button makes: not worth keeping. */
  private starter = '';
  private timer: ReturnType<typeof setTimeout> | undefined;
  private finished = false;
  private readonly listeners = new Set<() => void>();
  private readonly key: string;

  constructor(key: string, continued: KeptDraft | null = null) {
    this.key = key;
    this.initialSource = continued?.source ?? '';
    this.source = this.initialSource;
    this.seen = continued?.raw ?? null;
    this.status = continued ? 'kept' : 'empty';
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  /** Remember the untouched starting text. */
  start(starter: string) {
    this.starter = starter;
  }

  /** The text changed; it is stored within `KEEP_DELAY`. */
  note(source: string) {
    if (this.finished || source === this.source) return;
    this.source = source;
    // Not restarted by further typing, so steady typing is stored too.
    this.timer ??= setTimeout(() => this.flush(), KEEP_DELAY);
  }

  /** Store the latest text now. False when leaving would lose it. */
  flush(): boolean {
    clearTimeout(this.timer);
    this.timer = undefined;
    if (this.finished) return true;
    const nothing = !this.source.trim() || this.source === this.starter;
    try {
      const stored = localStorage.getItem(this.key);
      if (nothing) {
        // Only this window's own record goes, never another window's.
        if (stored !== null && stored === this.seen) {
          localStorage.removeItem(this.key);
          this.seen = null;
        }
        this.report('empty');
        return true;
      }
      const other = parse(stored);
      if (other?.source === this.source) {
        this.seen = other.raw;
      } else if (other && other.raw !== this.seen) {
        // Another window wrote since this one looked, so its text is newer.
        this.report('conflict');
        return false;
      } else {
        const raw = record(this.source);
        localStorage.setItem(this.key, raw);
        this.seen = raw;
      }
      this.report('kept');
      return true;
    } catch {
      if (nothing) return true;
      this.report('unavailable');
      return false;
    }
  }

  /** The assignment was created: remove the draft and write nothing more. */
  finish() {
    clearTimeout(this.timer);
    this.finished = true;
    const stored = readDraftText(this.key);
    if (stored !== null && stored === this.seen)
      removeNewAssignmentDraft(this.key);
  }

  private report(status: KeepStatus) {
    if (status === this.status) return;
    this.status = status;
    for (const listener of this.listeners) listener();
  }
}

/** The title written at the top of the text, for naming a draft. */
export function draftTitle(source: string) {
  // The block between the two `---` lines holds the title and page setup.
  const header = /^---\r?\n([\s\S]*?)\r?\n---/.exec(source)?.[1] ?? '';
  const written = /^title:[ \t]*(.*)$/m.exec(header)?.[1].trim() ?? '';
  const title = /^(["'])(.*)\1$/.exec(written)?.[2] ?? written;
  return title.trim() || 'Untitled assignment';
}

/** When a draft was changed, in words: "5 minutes ago", "yesterday at 3:04 PM". */
export function changedInWords(changedAt: string, now = new Date()) {
  const then = new Date(changedAt);
  const minutes = Math.floor((now.getTime() - then.getTime()) / 60_000);
  if (minutes < 1) return 'just now';
  if (minutes < 60)
    return `${minutes} ${minutes === 1 ? 'minute' : 'minutes'} ago`;
  const time = then.toLocaleTimeString([], {
    hour: 'numeric',
    minute: '2-digit',
  });
  const day = (date: Date) => date.toDateString();
  if (day(then) === day(now)) return `today at ${time}`;
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (day(then) === day(yesterday)) return `yesterday at ${time}`;
  return `on ${then.toLocaleDateString([], { dateStyle: 'medium' })} at ${time}`;
}
