import type { Submission } from '@/api/queries';
import { studentName, type Student } from '@/api/roster';
import { percentText, scoreText, type Column } from '@/lib/grade-columns';
import { unconfirmed } from '@/lib/unconfirmed';

export type GradesCsvRow = {
  submission: Submission;
  scores: (number | null | undefined)[];
  complete: boolean;
  total: number;
  possible: number;
};

// Spreadsheet apps run cells that start with these characters as formulas.
export function csvCell(value: string) {
  const start = value.normalize('NFKC').trimStart();
  const safe =
    /^[\t\r]/.test(value) ||
    (/^[=+\-@|]/.test(start) && Number.isNaN(Number(value)))
      ? `'${value}`
      : value;
  return /[",\n\r]/.test(safe) ? `"${safe.replaceAll('"', '""')}"` : safe;
}

/** The grades CSV's lines: "Name checked" says `No` for a student
 * nobody confirmed; the name and ID cells are never changed. */
export function gradesCsvLines(
  columns: Column[],
  rows: GradesCsvRow[],
  missing: Student[]
): string[][] {
  const header = [
    'Submission',
    'Student name',
    'Student ID',
    'Name checked',
    'Version',
    ...columns.map((column) => `Q${column.label} (${column.points})`),
    'Total',
    'Possible',
    'Percent',
    'Status',
  ];
  return [
    header,
    ...rows.map((row) => [
      String(row.submission.id),
      row.submission.student_name,
      row.submission.student_id,
      unconfirmed(row.submission) ? 'No' : 'Yes',
      row.submission.version ?? '',
      ...columns.map((_, index) => scoreText(row.scores[index])),
      scoreText(row.total),
      String(row.possible),
      percentText(row.total, row.possible),
      row.complete ? 'Graded' : 'In progress',
    ]),
    ...missing.map((student) => [
      '',
      studentName(student),
      student.sid,
      '',
      '',
      ...columns.map(() => ''),
      '',
      '',
      '',
      'No submission',
    ]),
  ];
}

export function gradesCsv(lines: string[][]) {
  return lines.map((line) => line.map(csvCell).join(',')).join('\n') + '\n';
}
