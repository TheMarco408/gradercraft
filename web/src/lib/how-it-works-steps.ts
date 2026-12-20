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
      'Upload the blank assignment and draw a box around each question.',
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
