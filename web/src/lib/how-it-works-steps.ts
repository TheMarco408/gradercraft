import {
  AnswerKeyIllustration,
  GradeIllustration,
  ReviewIllustration,
  UploadScansIllustration,
} from '@/components/home-illustrations';

/** The four steps: the home page's How it works, and the Help page. */
export const howItWorksSteps = [
  {
    title: 'Outline the template',
    description:
      'GraderCraft makes the printable assignment and its answer boxes from your questions. Or upload your own blank PDF and draw the boxes.',
    Illustration: AnswerKeyIllustration,
  },
  {
    title: 'Upload scans',
    description:
      'GraderCraft splits the stack by student and cuts out each answer.',
    Illustration: UploadScansIllustration,
  },
  {
    title: 'Grade',
    description: 'Score each question across the class against your rubric.',
    Illustration: GradeIllustration,
  },
  {
    title: 'Review',
    description: 'Check every score, then see how the class did.',
    Illustration: ReviewIllustration,
  },
];
