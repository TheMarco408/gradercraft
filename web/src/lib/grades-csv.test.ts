// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import type { Submission } from '@/api/queries';
import type { Student } from '@/api/roster';
import { csvCell, gradesCsv, gradesCsvLines } from '@/lib/grades-csv';

const submission = (
  id: number,
  name: string,
  known: 'confirmed' | 'matched' | 'read'
): Submission => ({
  student_name: name,
  student_id: `00${id}`,
  id,
  version: null,
  name_image_url: null,
  id_image_url: null,
  match_percent: known === 'matched' ? 100 : null,
  read_from_page: known === 'read',
  candidates: [],
  late: false,
  question_scores: { q1: 4 },
});

const row = (item: Submission) => ({
  submission: item,
  scores: [4],
  complete: true,
  total: 4,
  possible: 5,
});

it('marks students nobody confirmed and leaves the name and ID as they are', () => {
  const lines = gradesCsvLines(
    [{ id: 'q1', label: '1', points: 5 }],
    [
      row(submission(1, 'Ada Lovelace', 'confirmed')),
      row(submission(5, 'Ian Altaf', 'read')),
      row(submission(6, 'Alan Turing', 'matched')),
    ],
    [{ sid: '0099', first_name: 'Grace', last_name: 'Hopper' } as Student]
  );
  expect(lines[0]).toEqual([
    'Submission',
    'Student name',
    'Student ID',
    'Name checked',
    'Version',
    'Q1 (5)',
    'Total',
    'Possible',
    'Percent',
    'Status',
  ]);
  expect(lines[1].slice(0, 4)).toEqual(['1', 'Ada Lovelace', '001', 'Yes']);
  expect(lines[2].slice(0, 4)).toEqual(['5', 'Ian Altaf', '005', 'No']);
  expect(lines[3].slice(0, 4)).toEqual(['6', 'Alan Turing', '006', 'No']);
  // A roster student with no submission: nothing to check.
  expect(lines[4].slice(0, 4)).toEqual(['', 'Grace Hopper', '0099', '']);
  expect(lines[4].at(-1)).toBe('No submission');
  expect(lines.every((line) => line.length === lines[0].length)).toBe(true);
});

it('keeps cells safe from spreadsheet formulas', () => {
  expect(csvCell('=SUM(A1)')).toBe("'=SUM(A1)");
  expect(csvCell('-3')).toBe('-3');
  expect(csvCell('Altaf, Ivan')).toBe('"Altaf, Ivan"');
  expect(gradesCsv([['a', 'b']])).toBe('a,b\n');
});
