/** Keeps the start-up page's notes in step with the app's version. */
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { expect, it } from 'vitest';
import { notesFor, releaseNotes } from './release-notes';

/** The first `version = "..."` in a Cargo.toml of the app. */
function cargoVersion(file: string) {
  const text = readFileSync(
    path.resolve(import.meta.dirname, '../../..', file),
    'utf8'
  );
  return /^version = "(.*)"$/m.exec(text)?.[1];
}

it('has notes for the version being built, as the newest entry', () => {
  expect(releaseNotes[0].version).toBe(cargoVersion('Cargo.toml'));
  expect(releaseNotes[0].version).toBe(cargoVersion('apps/desktop/Cargo.toml'));
  expect(releaseNotes[0].changes.length).toBeGreaterThan(0);
});

it('falls back to the newest notes for an unknown version', () => {
  expect(notesFor(undefined)).toBe(releaseNotes[0]);
  expect(notesFor('99.0.0')).toBe(releaseNotes[0]);
});
