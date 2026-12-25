/**
 * The editor's Preview: a large view of the answer key, to read or print, of
 * the text as it is now, saved or not. The students' pages are in
 * `printed-pages-dialog.tsx`.
 */
import { Printer } from 'lucide-react';
import type { QAPreview } from '@/api/queries';
import { AnswerKeySheet } from './answer-key-sheet';
import { PreviewWindow } from './preview-window';
import { Button } from './ui/button';

export function KeyPreviewDialog({
  open,
  onOpenChange,
  preview,
  current,
  blocked = false,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  preview: QAPreview;
  /** Whether `preview` was read from the newest text and it has no errors. */
  current: boolean;
  /** Whether a change is still being read. */
  blocked?: boolean;
}) {
  return (
    <PreviewWindow
      open={open}
      onOpenChange={onOpenChange}
      title="Preview"
      versions={preview.document.versions ?? []}
      actions={
        <Button type="button" variant="outline" onClick={() => window.print()}>
          <Printer aria-hidden="true" />
          Print
        </Button>
      }
    >
      {(version) => (
        <>
          {!current && !blocked && (
            <p
              role="status"
              className="mx-auto mb-4 max-w-3xl border-s-2 ps-3 text-sm text-muted-foreground"
            >
              Your latest change has an error, so this shows the key as it was
              just before.
            </p>
          )}
          <AnswerKeySheet document={preview.document} version={version} />
        </>
      )}
    </PreviewWindow>
  );
}
