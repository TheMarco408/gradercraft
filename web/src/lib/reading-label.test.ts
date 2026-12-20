import { expect, it } from 'vitest';
import { readingLabel } from './reading-label';

it('labels a Tesseract reading rough and the assistant’s reading as its own', () => {
  expect(readingLabel('tesseract', 'tesseract')).toBe('rough reading');
  expect(readingLabel('vision-model', 'agent')).toBe('read by your assistant');
});

it('labels a choice measured on the scan', () => {
  for (const source of ['marked_choice', 'marked-choice'])
    expect(readingLabel(source, null)).toBe('read from the circled choice');
});

it('labels nothing else', () => {
  expect(readingLabel('vision-model', 'ollama')).toBeNull();
  expect(readingLabel('text-layer', null)).toBeNull();
  expect(readingLabel(null, null)).toBeNull();
});
