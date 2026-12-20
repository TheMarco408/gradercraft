import type { StyleBox } from '@/api/assignment-styles';

/** The areas a teacher marks on page 1 of a blank assignment to make an assignment style. */
export type StyleArea = 'header' | 'title' | 'name_field' | 'student_id_field';
export type StyleAreas = Partial<Record<StyleArea, StyleBox>>;

export const STYLE_AREAS: {
  key: StyleArea;
  label: string;
  hint: string;
  required: boolean;
  tone: string;
}[] = [
  {
    key: 'header',
    label: 'Header',
    hint: 'Everything to keep at the top of page 1: logo, course name, name and ID lines.',
    required: true,
    tone: 'border-sky-600 bg-sky-500/10 text-sky-800 dark:text-sky-200',
  },
  {
    key: 'title',
    label: 'Title',
    hint: 'The old title. It is covered and the new assignment’s title is written here.',
    required: false,
    tone: 'border-amber-600 bg-amber-500/15 text-amber-900 dark:text-amber-200',
  },
  {
    key: 'name_field',
    label: 'Name',
    hint: 'Where students write their name, so it can be read from the scans.',
    required: true,
    tone: 'border-emerald-600 bg-emerald-500/15 text-emerald-900 dark:text-emerald-200',
  },
  {
    key: 'student_id_field',
    label: 'Student ID',
    hint: 'Where students write their ID, if the assignment asks for one.',
    required: false,
    tone: 'border-violet-600 bg-violet-500/15 text-violet-900 dark:text-violet-200',
  },
];
