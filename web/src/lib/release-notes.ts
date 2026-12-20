/**
 * What changed in each version, for the start-up page: the few things a
 * teacher would notice, newest version first. Keep to about four, so that the
 * page fits its window. Add an entry when the version number changes; a test
 * fails when the current version has none.
 */

export type ReleaseNotes = {
  version: string;
  changes: { title: string; text: string }[];
};

export const releaseNotes: ReleaseNotes[] = [
  {
    version: '0.1.0',
    changes: [
      {
        title: 'New start-up page',
        text: 'Tips and recent updates. You can skip it in Course settings.',
      },
      {
        title: 'A second layout for grading',
        text: 'Put the student response across the bottom half of the screen.',
      },
      {
        title: 'Needs a look',
        text: 'Review grades lists what to check before you hand back.',
      },
      {
        title: 'Change the answer key after grading',
        text: 'Fix points, answers or a rubric, and the grades follow.',
      },
    ],
  },
];

/** The notes of this version, or the newest ones when it has none. */
export function notesFor(version: string | undefined): ReleaseNotes {
  return (
    releaseNotes.find((notes) => notes.version === version) ?? releaseNotes[0]
  );
}
