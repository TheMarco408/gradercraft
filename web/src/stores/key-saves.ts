import { create } from 'zustand';

/**
 * The last answer-key save that changed saved grades, so the
 * Answers & rubric page can say so and offer Undo: saving `before` back over
 * `after` re-scores the grades the same way.
 */
export type KeySave = {
  assignmentId: string;
  regraded: number;
  /** Set when the save added standard rubrics to this many questions. */
  added?: number;
  /** Set when the save came from Import answers…: how many questions it changed. */
  imported?: number;
  before: string;
  after: string;
};

type KeySaves = {
  last: KeySave | null;
  // Bumped by Undo, so an editor holding the old text opens the restored key.
  undone: number;
  record: (save: KeySave) => void;
  clear: () => void;
  markUndone: () => void;
};

export const useKeySaves = create<KeySaves>()((set) => ({
  last: null,
  undone: 0,
  record: (last) => set({ last }),
  clear: () => set({ last: null }),
  markUndone: () => set((state) => ({ last: null, undone: state.undone + 1 })),
}));
