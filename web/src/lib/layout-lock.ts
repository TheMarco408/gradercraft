import { createContext, useContext } from 'react';

/**
 * Why a question's answer space and page break cannot change, or null when
 * they can. Set on a graded assignment: its papers were printed
 * and scanned with this layout, and the server refuses a change to it.
 */
export const LayoutLock = createContext<string | null>(null);

export const LAYOUT_LOCKED =
  'Stays as printed: these papers are already scanned. Duplicate the assignment to change it.';

export const useLayoutLock = () => useContext(LayoutLock);
