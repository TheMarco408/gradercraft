/** The side panel of the Markdown view: how an answer key is written. */
import { useId } from 'react';
import { X } from 'lucide-react';
import { QAFormatGuide } from './qa-format-guide';
import { Button } from './ui/button';

export function FormatGuidePanel({ onClose }: { onClose: () => void }) {
  const headingId = useId();
  return (
    <section
      className="flex min-h-0 min-w-0 flex-1 flex-col"
      aria-labelledby={headingId}
    >
      <div className="flex shrink-0 items-center gap-4 border-b pb-2">
        <h2 id={headingId} className="flex min-h-11 items-center font-medium">
          Format guide
        </h2>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          className="ms-auto"
          aria-label="Close side panel"
          title="Close side panel"
          onClick={onClose}
        >
          <X aria-hidden="true" />
        </Button>
      </div>
      <div className="custom-scrollbar min-h-0 flex-1 overflow-y-auto pe-2 pt-2">
        <QAFormatGuide />
      </div>
    </section>
  );
}
