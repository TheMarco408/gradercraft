/**
 * "See printed pages" of Page setup: the pages students get, made from the
 * answer key as it is now, saved or not. Clicking a question edits it.
 */
import type { ComponentProps } from 'react';
import { PreviewWindow } from './preview-window';
import { StudentPdf } from './student-pdf';

/**
 * The versions whose printed pages GraderCraft makes, or `null` when there is
 * nothing to show because the teacher uploaded the PDF of every version.
 */
export function printableVersions(
  versions: readonly string[],
  ownPdf: readonly string[]
): string[] | null {
  // An assignment without versions is stored under an empty version name.
  if (!versions.length) return ownPdf.includes('') ? null : [];
  const made = versions.filter((version) => !ownPdf.includes(version));
  return made.length ? made : null;
}

export function PrintedPagesDialog({
  open,
  onOpenChange,
  versions,
  ...pdf
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** From `printableVersions`. */
  versions: readonly string[];
} & Omit<ComponentProps<typeof StudentPdf>, 'version'>) {
  return (
    <PreviewWindow
      open={open}
      onOpenChange={onOpenChange}
      title="Printed pages"
      versions={versions}
    >
      {(version) => <StudentPdf {...pdf} version={version} />}
    </PreviewWindow>
  );
}
