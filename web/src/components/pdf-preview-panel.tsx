/**
 * The side panel of the Questions view: the pages students will get, drawn
 * again after each change, so the teacher sees how the assignment looks while
 * writing it. A paper printed partly from the teacher's own PDF shows the same
 * pages in `printed-pages-dialog.tsx`.
 */
import { useId, useState, type ComponentProps } from 'react';
import { X } from 'lucide-react';
import type { QAPreview } from '@/api/queries';
import { StudentPdf } from './student-pdf';
import { Button } from './ui/button';
import { VersionChoice } from './version-choice';

export function PdfPreviewPanel({
  preview,
  onClose,
  ...pdf
}: {
  /** The questions as last read; undefined before there is a question. */
  preview?: QAPreview;
  onClose: () => void;
} & Omit<ComponentProps<typeof StudentPdf>, 'version' | 'preview'>) {
  const headingId = useId();
  const [chosen, setChosen] = useState('');
  const versions = preview?.document.versions ?? [];
  // A chosen version can be removed while the panel is open. 'A' is what the
  // PDF calls the only version of an assignment without any.
  const version = versions.includes(chosen) ? chosen : (versions[0] ?? 'A');
  return (
    <section
      className="flex min-h-0 min-w-0 flex-1 flex-col"
      aria-labelledby={headingId}
    >
      <div className="flex shrink-0 flex-wrap items-center gap-x-4 border-b pb-2">
        <h2 id={headingId} className="flex min-h-11 items-center font-medium">
          PDF preview
        </h2>
        <VersionChoice
          versions={versions}
          value={version}
          onChange={setChosen}
        />
        <Button
          type="button"
          variant="ghost"
          size="icon"
          className="ms-auto"
          aria-label="Close PDF preview"
          title="Close PDF preview"
          onClick={onClose}
        >
          <X aria-hidden="true" />
        </Button>
      </div>
      <div className="custom-scrollbar min-h-0 flex-1 overflow-y-auto pe-2 pt-3">
        {preview ? (
          <StudentPdf {...pdf} preview={preview} version={version} />
        ) : (
          <p className="text-muted-foreground">
            The pages students get appear here once the assignment has a
            question.
          </p>
        )}
      </div>
    </section>
  );
}
