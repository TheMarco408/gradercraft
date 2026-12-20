import { describe, expect, it } from 'vitest';
import type { ScanSetup } from '@/api/scan-setup';
import { checksText, pagesOverride, pagesSummary } from './scan-setup';

const version = (name: string, pages: number | null) => ({
  version: name,
  template_pages: pages,
  generated: false,
  pages_per_student: null,
  pages,
});
const setup = (versions: ScanSetup['versions'], pages: number | null) =>
  ({
    versions,
    pages,
    split_automatically: true,
    check_splits: null,
    course_check_splits: 'always',
    reason: '',
  }) as ScanSetup;

describe('pagesSummary', () => {
  it('names the pages per student', () => {
    expect(pagesSummary(setup([version('', 4)], 4))).toBe(
      'Prints on 4 pages per student'
    );
    expect(pagesSummary(setup([version('', 1)], 1))).toBe(
      'Prints on 1 page per student'
    );
  });

  it('lists versions of different lengths', () => {
    expect(pagesSummary(setup([version('A', 4), version('B', 5)], null))).toBe(
      'Versions print on 4 pages (A), 5 pages (B)'
    );
  });

  it('says when the count is not known', () => {
    expect(pagesSummary(setup([version('', null)], null))).toBe(
      'Pages per student not known yet'
    );
  });
});

describe('pagesOverride', () => {
  it('sends nothing for an empty field or the template count', () => {
    expect(pagesOverride('', 4)).toBeNull();
    expect(pagesOverride(' 4 ', 4)).toBeNull();
  });

  it('sends a different whole number', () => {
    expect(pagesOverride('5', 4)).toBe(5);
  });

  it('refuses fractions, zero and too many', () => {
    expect(pagesOverride('2.5', 4)).toBe('invalid');
    expect(pagesOverride('0', 4)).toBe('invalid');
    expect(pagesOverride('101', 4)).toBe('invalid');
  });
});

it('checksText reads each choice', () => {
  expect(checksText('always')).toBe('Check each split');
  expect(checksText('skip_when_clean')).toBe(
    'Skip the check when nothing looks wrong'
  );
});
