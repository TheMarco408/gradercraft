/**
 * Whether the Outline page is in "Full height": its heading, notes and
 * breadcrumb are hidden so the template and the questions fill the window.
 *
 * The page, its editor and the page shell each hide or show their own part, so
 * they share this one flag. It is deliberately not saved: leaving the page
 * turns it off.
 */
import { create } from 'zustand';

export const useOutlineFullHeight = create<{ fullHeight: boolean }>(() => ({
  fullHeight: false,
}));

/** Turn the Outline page's full height on or off. */
export function setOutlineFullHeight(fullHeight: boolean) {
  useOutlineFullHeight.setState({ fullHeight });
}
