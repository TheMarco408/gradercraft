// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import { bugReportDetails, formatBytes, formatMemory } from '@/lib/help-format';
import type { ComputerDetails } from '@/api/help';

const computer: ComputerDetails = {
  app_version: '0.9.0',
  os_name: 'macOS',
  os_version: '15.6',
  architecture: 'x86_64',
  computer_name: "Marie's MacBook Pro",
  processor: 'Intel Core i7',
  cores: 8,
  physical_cores: 4,
  memory_bytes: 34_359_738_368,
  tesseract_version: '5.5.0',
  courses_folder: '~/GraderCraft',
  disk_free_bytes: 120_000_000_000,
  disk_total_bytes: 500_000_000_000,
};

it('leaves the computer name and folders out of copied bug-report details', () => {
  const details = bugReportDetails(computer);
  expect(details).not.toContain('Marie');
  expect(details).not.toContain('GraderCraft/');
  expect(details).toContain('macOS 15.6 (x86_64)');
  expect(details).toContain('Memory: 32 GB');
  expect(details).toContain('Tesseract: 5.5.0');
  expect(bugReportDetails({ ...computer, tesseract_version: null })).toContain(
    'Tesseract: not installed (optional)'
  );
});

it('writes sizes the way people read them', () => {
  expect(formatBytes(512)).toBe('512 bytes');
  expect(formatBytes(1_500)).toBe('1.5 KB');
  expect(formatBytes(47_500_000)).toBe('48 MB');
  expect(formatBytes(null)).toBe('Unknown');
});

it('writes memory the way the computer labels it', () => {
  expect(formatMemory(8 * 1024 ** 3)).toBe('8 GB');
  expect(formatMemory(512 * 1024 ** 2)).toBe('512 MB');
  expect(formatMemory(null)).toBe('Unknown');
});
