import { searchable } from './search';

/** Pages a topic can send someone to, inside a course. */
export type CoursePage =
  | '/assignments'
  | '/assignments/new'
  | '/people'
  | '/settings'
  | '/settings/styles/new'
  | '/setup';

/** Pages of one assignment; the Help page fills in which assignment. */
export type AssignmentPage =
  | '/assignments/$assignmentId'
  | '/assignments/$assignmentId/questions'
  | '/assignments/$assignmentId/outline'
  | '/assignments/$assignmentId/scans'
  | '/assignments/$assignmentId/submissions'
  | '/assignments/$assignmentId/grade'
  | '/assignments/$assignmentId/review'
  | '/assignments/$assignmentId/statistics'
  | '/assignments/$assignmentId/assistant';

export type HelpDestination =
  | { course: CoursePage }
  | { assignment: AssignmentPage }
  /** The list of courses, served by the server rather than by a course. */
  | { courses: true }
  /** The This computer page, which opens with or without a course. */
  | { computer: true }
  /** Somewhere on screen everywhere (the sidebar), or the command line. */
  | { nowhere: true };

export type HelpTopic = {
  id: string;
  title: string;
  description: string;
  /** Where it is, as the person would click to it. */
  where: string;
  /** Other words someone might search with. */
  keywords: string[];
  destination: HelpDestination;
  /** Hidden from a grader who joined: they cannot open it. */
  instructor?: boolean;
};

export const helpTopics: HelpTopic[] = [
  {
    id: 'create-course',
    title: 'Create a course',
    description: 'Start a course with its number, name and term.',
    where: 'Courses → Create course',
    keywords: ['class', 'section', 'term', 'new'],
    destination: { courses: true },
    instructor: true,
  },
  {
    id: 'delete-course',
    title: 'Delete or remove a course',
    description:
      'Delete erases a course and its files for good; Remove only takes it off the list and keeps its files.',
    where: 'Courses → a course card, or Settings → Delete course',
    keywords: ['erase', 'trash', 'clean up', 'remove', 'free space'],
    destination: { courses: true },
    instructor: true,
  },
  {
    id: 'next-term',
    title: 'Start next term from a course',
    description:
      'Make a new course with this one’s answer keys, pictures, styles and settings, and none of its students or grades.',
    where: 'Settings → Next term → Start next term…',
    keywords: ['semester', 'reuse', 'new term', 'copy course', 'roll over'],
    destination: { course: '/settings' },
    instructor: true,
  },
  {
    id: 'archive-course',
    title: 'Archive an old course to free space',
    description:
      'Save a course copy, then delete the course. The dialog says how much space that frees.',
    where: 'Settings → Next term → Archive course…',
    keywords: ['free space', 'old course', 'backup', 'delete', 'storage'],
    destination: { course: '/settings' },
    instructor: true,
  },
  {
    id: 'course-copy',
    title: 'Save a course copy',
    description:
      'Save a whole course, grades and history included, as one encrypted file, to keep it or free space.',
    where: 'Settings → Course copies → Save a course copy…',
    keywords: ['backup', 'archive', 'export', 'free space', 'encrypt', 'keep'],
    destination: { course: '/settings' },
    instructor: true,
  },
  {
    id: 'open-course-copy',
    title: 'Open a course copy',
    description:
      'Bring a saved course copy back as a new course, from this or another computer.',
    where: 'Courses → Open a course copy…',
    keywords: ['restore', 'backup', 'import', 'archive', 'bring back'],
    destination: { courses: true },
    instructor: true,
  },
  {
    id: 'encrypt-copies',
    title: 'Encrypt course copies',
    description:
      'On by default: a copy needs your passphrase to open. Turn it off for a plain zip.',
    where: 'Settings → Course copies',
    keywords: ['passphrase', 'password', 'encryption', 'keychain'],
    destination: { course: '/settings' },
    instructor: true,
  },
  {
    id: 'new-assignment',
    title: 'Create an assignment',
    description:
      'Write the questions, with a preview of the PDF beside them, then press Add answers & rubric; or upload your own blank assignment PDF and find its answer areas.',
    where: 'Assignments → Create assignment',
    keywords: [
      'quiz',
      'homework',
      'exam',
      'test',
      'template',
      'upload pdf',
      'pdf preview',
    ],
    destination: { course: '/assignments/new' },
    instructor: true,
  },
  {
    id: 'copy-pdf-assistant',
    title: 'Copy a PDF with your AI assistant',
    description:
      'Give a blank assignment PDF, typed or scanned, never a student’s paper, to your own AI assistant. It copies the PDF into questions in a folder beside the course. Open the result shows them in the editor to check; nothing is created until you press Create. Folders stay until you press Delete folder.',
    where: 'Create assignment → Copy a PDF with your AI assistant',
    keywords: [
      'ai',
      'assistant',
      'import',
      'copy',
      'typed',
      'scanned',
      'blank',
      'folder',
      'upload pdf',
    ],
    destination: { course: '/assignments/new' },
    instructor: true,
  },
  {
    id: 'answers-rubric',
    title: 'Set correct answers and rubrics',
    description:
      'Write each question’s correct answer (several allowed; for choices, mark the correct ones) and rubric with feedback, then Save changes. A question with choices is not scored until it has a correct one. Points, wording and choices are on Questions. Rubric criteria can be put in named groups, with one choice or any number. Preview shows the answer key to read or print.',
    where: 'An assignment → Answers & rubric',
    keywords: [
      'answer key',
      'rubric',
      'points',
      'correct answer',
      'partial credit',
      'multiple choice',
      'rubric group',
      'preview',
      'print answer key',
    ],
    destination: { assignment: '/assignments/$assignmentId' },
  },
  {
    id: 'edit-questions',
    title: 'Edit questions and the printed layout',
    description:
      'Change questions, points, pictures and code, choose the answer type (written, multiple choice or select all that apply) and how many choices, give answer space and start a new page. A picture by the instructions is added right below them. Page setup holds the date and time limit, where the name and ID go (under the title, or in the top left or right corner), a cover page (the questions then start on page 2), a heading and its picture, a subtitle, the footer and page numbers, extra pages and a formula sheet; it closes when you move on. The PDF students get is beside the questions; click a question there to edit it. An assignment made from your own PDF has all of this on Answers & rubric.',
    where: 'An assignment → Questions',
    keywords: [
      'questions',
      'answer type',
      'number of choices',
      'select all that apply',
      'wording',
      'preview',
      'print',
      'picture',
      'code',
      'answer key',
      'heading',
      'subtitle',
      'footer',
      'page numbers',
      'extra pages',
      'formula sheet',
      'time limit',
      'name',
      'student id',
      'cover page',
      'corner',
    ],
    destination: { assignment: '/assignments/$assignmentId/questions' },
    instructor: true,
  },
  {
    id: 'question-parts',
    title: 'Split a question into parts (1a, 1b)',
    description:
      'Add parts turns a question into parts a and b: its answer, rubric and points move to part a, and part b starts empty. Add part adds the next letter; each part has its own answer, rubric, points and space. Undo puts the question back.',
    where: 'An assignment → Questions → a question → Add parts',
    keywords: [
      'parts',
      'subquestion',
      'sub-question',
      '1a',
      'part a',
      'split',
      'question group',
    ],
    destination: { assignment: '/assignments/$assignmentId/questions' },
    instructor: true,
  },
  {
    id: 'balance-points',
    title: 'Balance points to a total',
    description:
      'Scale question points so the assignment adds up to the total you want; Undo balance puts them back.',
    where: 'An assignment → Questions → Balance points',
    keywords: ['total', 'scale', 'rescale', 'out of'],
    destination: { assignment: '/assignments/$assignmentId/questions' },
    instructor: true,
  },
  {
    id: 'outline',
    title: 'Draw or check answer areas',
    description:
      'GraderCraft makes the outline for you when you save an assignment written in GraderCraft: its PDF and the answer boxes for each version, so Scans knows the pages of each student. Boxes you moved by hand stay while the printed page is the same; when the printed page changes, the boxes are made again and those moves are lost. A PDF you uploaded is never changed, and nothing is once there are scans or submissions. For your own PDF, draw the boxes here. Use generated PDF is for assignments made earlier, or when the PDF could not be made. The Outline lists your questions and points but does not change them: edit questions on Questions, or on Answers & rubric for your own PDF.',
    where: 'An assignment → Outline',
    keywords: [
      'box',
      'region',
      'crop',
      'template',
      'areas',
      'versions',
      'edit questions',
      'points',
      'automatic',
      'generated',
      'make again',
    ],
    destination: { assignment: '/assignments/$assignmentId/outline' },
    instructor: true,
  },
  {
    id: 'scans',
    title: 'Upload scans',
    description:
      'Upload the scanned stack; GraderCraft splits it by student and cuts out each answer.',
    where: 'An assignment → Scans',
    keywords: ['scan', 'pdf', 'upload', 'split', 'pages per student'],
    destination: { assignment: '/assignments/$assignmentId/scans' },
    instructor: true,
  },
  {
    id: 'canvas-import',
    title: 'Import submissions from Canvas',
    description: 'Bring in a Canvas submissions zip as identified submissions.',
    where: 'An assignment → Scans → Import from Canvas',
    keywords: ['canvas', 'lms', 'zip', 'download'],
    destination: { assignment: '/assignments/$assignmentId/scans' },
    instructor: true,
  },
  {
    id: 'read-answers',
    title: 'Read handwritten answers into text',
    description:
      'Turn answer pictures into text with your AI assistant first, a built-in AI with an API key second, or a local model (weaker for handwriting). Without AI you grade from the answer picture. A circled multiple-choice answer is read from the scan without AI and scored by the answer key at once. A written answer that says exactly what the key says gets full points too; any other is left for you.',
    where: 'An assignment → Submissions → Read answers',
    keywords: [
      'ocr',
      'handwriting',
      'text',
      'transcribe',
      'rough reading',
      'circled',
      'multiple choice',
    ],
    destination: { assignment: '/assignments/$assignmentId/submissions' },
    instructor: true,
  },
  {
    id: 'grade',
    title: 'Grade question by question',
    description:
      'Score one question across the whole class with your rubric; press ? there for its keys, and V to put the student response across the bottom half of the screen. On a wide window, drag the borders between the parts to resize them; double-click a border to reset it.',
    where: 'An assignment → Grade',
    keywords: [
      'score',
      'mark',
      'rubric',
      'feedback',
      'comment',
      'layout',
      'view',
      'resize',
    ],
    destination: { assignment: '/assignments/$assignmentId/grade' },
  },
  {
    id: 'full-paper',
    title: 'See the full paper while grading',
    description:
      'Under the student response, choose Full paper to see all of the student’s pages, with this question’s boxes outlined, to read work outside the box. Choose Answer, or press P, to switch between them. Your choice stays as you move between students. Open in new tab opens what is shown.',
    where: 'An assignment → Grade → Student response → Full paper',
    keywords: [
      'whole page',
      'entire paper',
      'pdf',
      'scan',
      'context',
      'switch',
    ],
    destination: { assignment: '/assignments/$assignmentId/grade' },
  },
  {
    id: 'anonymous',
    title: 'Grade without seeing names',
    description:
      'Hide student names while grading and reviewing. In Full paper, the name and ID areas are covered, but a name written somewhere else on a page can still show.',
    where: 'An assignment → Grade → Tools → Anonymous grading',
    keywords: ['blind', 'hide names', 'anonymous', 'bias'],
    destination: { assignment: '/assignments/$assignmentId/grade' },
  },
  {
    id: 'ai-drafts',
    title: 'AI draft grades',
    description:
      'Ask your AI assistant first, or use the built-in AI with an API key, to suggest a score and feedback for you to accept or change. It is offered only when an AI that can read handwriting is set up.',
    where: 'An assignment → Grade → Tools → Draft grades with built-in AI',
    keywords: ['ai', 'suggest', 'auto grade', 'draft'],
    destination: { assignment: '/assignments/$assignmentId/grade' },
    instructor: true,
  },
  {
    id: 'review',
    title: 'Review grades',
    description:
      'Check every student’s total and each score before handing back. Needs a look lists missing pages, unknown students, doubtful readings and grades to check.',
    where: 'An assignment → Review grades',
    keywords: ['check', 'totals', 'gradebook', 'results', 'needs a look'],
    destination: { assignment: '/assignments/$assignmentId/review' },
  },
  {
    id: 'feedback-pdfs',
    title: 'Download feedback PDFs',
    description: 'Each student’s paper with scores and comments, to hand back.',
    where: 'An assignment → Review grades → Feedback PDF',
    keywords: ['return', 'hand back', 'annotated', 'pdf', 'download'],
    destination: { assignment: '/assignments/$assignmentId/review' },
  },
  {
    id: 'canvas-export',
    title: 'Send grades to Canvas',
    description:
      'Fill a Canvas gradebook file, or send grades straight to Canvas.',
    where: 'An assignment → Review grades → Canvas',
    keywords: ['canvas', 'lms', 'upload grades', 'gradebook', 'csv', 'export'],
    destination: { assignment: '/assignments/$assignmentId/review' },
    instructor: true,
  },
  {
    id: 'statistics',
    title: 'See how the class did',
    description: 'Score distributions and how each question went.',
    where: 'An assignment → Statistics',
    keywords: [
      'stats',
      'average',
      'mean',
      'chart',
      'distribution',
      'analytics',
    ],
    destination: { assignment: '/assignments/$assignmentId/statistics' },
  },
  {
    id: 'assistant',
    title: 'Ask the AI assistant',
    description:
      'Press Prepare for your assistant, open it in the copy, then Merge results. It reads handwriting and grades from a copy with names and IDs painted out; a finished copy is deleted after its merge.',
    where: 'An assignment → AI assistant',
    keywords: ['ai', 'chat', 'ask'],
    destination: { assignment: '/assignments/$assignmentId/assistant' },
    instructor: true,
  },
  {
    id: 'students',
    title: 'Add students',
    description: 'Type students in or import a roster file.',
    where: 'People → Students',
    keywords: ['roster', 'csv', 'import', 'class list', 'names'],
    destination: { course: '/people' },
    instructor: true,
  },
  {
    id: 'graders',
    title: 'Add graders and TAs',
    description: 'Let other people grade this course with you.',
    where: 'People → Staff (once sign-in is turned on)',
    keywords: ['ta', 'grader', 'share', 'staff', 'access', 'sign-in', 'google'],
    destination: { course: '/people' },
    instructor: true,
  },
  {
    id: 'course-details',
    title: 'Change course details',
    description: 'Course number, name and term.',
    where: 'Settings',
    keywords: ['rename', 'number', 'term', 'year'],
    destination: { course: '/settings' },
    instructor: true,
  },
  {
    id: 'points-settings',
    title: 'Starting points and rubric',
    description:
      'The points a new question starts with, its standard rubric, and the total Balance points aims for.',
    where: 'Settings → Points',
    keywords: ['default points', 'partial credit', 'total', 'rubric'],
    destination: { course: '/settings' },
    instructor: true,
  },
  {
    id: 'checks',
    title: 'Which checks to skip',
    description:
      'Remembered choices about checking found answer areas and scan splits.',
    where: 'Settings → Checks',
    keywords: ['skip', 'confirm', 'split check', 'review splits'],
    destination: { course: '/settings' },
    instructor: true,
  },
  {
    id: 'styles',
    title: 'Assignment styles and headers',
    description:
      'How generated assignments look: your own header, fonts, answer boxes and lines.',
    where: 'Settings → Assignment styles',
    keywords: [
      'header',
      'font',
      'layout',
      'answer box',
      'lined',
      'grid',
      'look',
    ],
    destination: { course: '/settings' },
    instructor: true,
  },
  {
    id: 'build-header',
    title: 'Build my own header',
    description:
      'Make a header with your course, name and ID lines, and a footer.',
    where: 'Settings → Assignment styles → Build my own header',
    keywords: ['header', 'name line', 'footer', 'page number'],
    destination: { course: '/settings/styles/new' },
    instructor: true,
  },
  {
    id: 'own-paper',
    title: 'Answers on the student’s own paper',
    description:
      'When a student answered on lined or blank paper, or outside the printed box, draw boxes on that one paper to show where each answer is. Questions without a box show the whole pages. The boxes stay when the class outline changes. AI only gets pictures from such a paper once you mark the name or say there is none.',
    where: 'Grade → Tools → Mark answers',
    keywords: [
      'own paper',
      'lined',
      'blank',
      'loose leaf',
      'notebook',
      'box',
      'crop',
      'outline',
      'whole page',
    ],
    destination: { assignment: '/assignments/$assignmentId/grade' },
  },
  {
    id: 'setup-ai',
    title: 'Set up AI',
    description:
      'Choose how handwriting is read and graded: your AI assistant, a built-in AI with an API key, or a local model (weaker for handwriting).',
    where: 'Setup',
    keywords: ['ai', 'key', 'openai', 'ollama'],
    destination: { course: '/setup' },
    instructor: true,
  },
  {
    id: 'updates',
    title: 'Update GraderCraft',
    description:
      'Check whether there is a newer version, then use Update and restart in the desktop app, or download it elsewhere. GraderCraft can also check by itself. Your courses and grades are kept.',
    where:
      'Sidebar, bottom: the screen button beside the sun or moon → Updates',
    keywords: [
      'upgrade',
      'new version',
      'latest',
      'download',
      'release',
      'restart',
    ],
    destination: { computer: true },
    instructor: true,
  },
  {
    id: 'this-computer',
    title: 'Check that this computer is ready',
    description:
      'See the version you have and whether everything GraderCraft uses is working. It needs no course.',
    where: 'Sidebar, bottom: the screen button beside the sun or moon',
    keywords: ['health', 'version', 'install', 'tesseract', 'ollama', 'check'],
    destination: { computer: true },
    instructor: true,
  },
  {
    id: 'dark-mode',
    title: 'Dark mode, colors and high contrast',
    description:
      'Light, dark or your system’s setting; the main-button color (green, blue, purple or gray); and high contrast.',
    where: 'Sidebar, bottom: the sun or moon button',
    keywords: [
      'theme',
      'dark',
      'light',
      'appearance',
      'color',
      'accent',
      'contrast',
      'projector',
    ],
    destination: { nowhere: true },
  },
  {
    id: 'interface-style',
    title: 'Interface style: Classic or Modern',
    description:
      'Classic (the default) is plain and still. Modern colors rubric items by credit (green full, amber partial, red none, blue bonus), animates the score, rounds cards, colors the statistics and the question editor (rubric items by credit, tinted question cards and section titles, buttons colored by what they do). What Modern costs: short animations (none when your computer is set to reduce motion); a little more drawing work, so long lists can scroll less smoothly on an older computer and a laptop battery lasts slightly less; memory use is about the same.',
    where: 'Sidebar, bottom: the sun or moon button, then Style',
    keywords: [
      'modern',
      'classic',
      'style',
      'animation',
      'motion',
      'colorful',
      'rubric colors',
      'look',
    ],
    destination: { nowhere: true },
  },
  {
    id: 'start-page',
    title: 'Skip the start-up page',
    description:
      'Open GraderCraft straight on your courses, without the page with the steps, tips and recent updates.',
    where: 'Settings → Start-up page',
    keywords: ['home', 'welcome', 'tips', 'launch', 'animation', 'version'],
    destination: { course: '/settings' },
    instructor: true,
  },
  {
    id: 'quit',
    title: 'Quit GraderCraft',
    description: 'Stop GraderCraft for every open course.',
    where: 'Sidebar, bottom: Quit',
    keywords: ['close', 'exit', 'stop', 'shut down'],
    destination: { nowhere: true },
  },
];

/** Topics whose title, description, place or keywords hold every word typed. */
export function searchTopics(topics: HelpTopic[], query: string) {
  const words = searchable(query).split(' ').filter(Boolean);
  if (!words.length) return topics;
  return topics.filter((topic) => {
    const text = searchable(
      [topic.title, topic.description, topic.where, ...topic.keywords].join(' ')
    );
    return words.every((word) => text.includes(word));
  });
}
