import type { CheckSplitsChoice, ScanSetup } from '@/api/scan-setup';

export const MAX_PAGES_PER_STUDENT = 100;

export const pagesText = (count: number) =>
  count === 1 ? '1 page' : `${count} pages`;

const versionName = (version: string) => version || 'This assignment';

/** One line about what each student hands in. */
export function pagesSummary(setup: ScanSetup): string {
  if (setup.pages) return `Prints on ${pagesText(setup.pages)} per student`;
  const known = setup.versions.filter((item) => item.pages);
  if (known.length > 1 && known.length === setup.versions.length)
    return `Versions print on ${known
      .map((item) => `${pagesText(item.pages!)} (${versionName(item.version)})`)
      .join(', ')}`;
  return 'Pages per student not known yet';
}

export function checksText(choice: CheckSplitsChoice): string {
  return choice === 'always'
    ? 'Check each split'
    : 'Skip the check when nothing looks wrong';
}

/** The pages to send for one version: null uses the template's count. */
export function pagesOverride(
  value: string,
  templatePages: number | null
): number | null | 'invalid' {
  const trimmed = value.trim();
  if (!trimmed) return null;
  const count = Number(trimmed);
  if (!Number.isInteger(count) || count < 1 || count > MAX_PAGES_PER_STUDENT)
    return 'invalid';
  return count === templatePages ? null : count;
}
