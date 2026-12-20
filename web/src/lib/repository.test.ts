/** Keeps the app's GitHub link the same as the address in Cargo.toml. */
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { expect, it } from 'vitest';
import { repositoryUrl } from './repository';

it('links to the repository named in Cargo.toml', () => {
  const text = readFileSync(
    path.resolve(import.meta.dirname, '../../../Cargo.toml'),
    'utf8'
  );
  expect(/^repository = "(.*)"$/m.exec(text)?.[1]).toBe(repositoryUrl);
});
