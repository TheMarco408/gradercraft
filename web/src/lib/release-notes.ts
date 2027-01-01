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
    version: '0.4.0',
    changes: [
      {
        title: 'Update and restart',
        text: 'Install new versions with one button on This computer.',
      },
      {
        title: 'Questions page',
        text: 'Design the assignment first, then add answers and rubrics.',
      },
      {
        title: 'Full paper while grading',
        text: "Switch between the answer and all of the student's pages.",
      },
      {
        title: 'Late papers',
        text: 'Add one paper at any time; late ones are labelled.',
      },
    ],
  },
  {
    version: '0.3.0',
    changes: [
      {
        title: 'Check for updates',
        text: 'See whether there is a newer GraderCraft and download it.',
      },
      {
        title: 'This computer',
        text: 'A new page shows whether everything needed to grade is working.',
      },
    ],
  },
  {
    version: '0.2.0',
    changes: [
      {
        title: 'Matching answers are scored for you',
        text: 'A written answer that matches the key gets full points once it is read.',
      },
      {
        title: 'Scan check',
        text: 'The Scans page finds turned, out-of-order, blank or cut-off pages.',
      },
      {
        title: "Answers on a student's own paper",
        text: 'Mark where each answer is when a student used their own paper.',
      },
      {
        title: 'Suggest another student',
        text: 'Graders suggest whose paper it is, and an instructor decides.',
      },
    ],
  },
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
