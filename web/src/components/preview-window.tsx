/**
 * A window over almost the whole page, for reading something large: the answer
 * key, or the printed pages. It has a title, a choice of version, the view's
 * own buttons and Close.
 */
import { useState, type ReactNode } from 'react';
import { Dialog } from '@base-ui/react/dialog';
import { X } from 'lucide-react';
import { usePortalContainer } from '@/lib/portal-container';
import { VersionChoice } from './version-choice';
import { Button } from './ui/button';

type Contents = {
  title: string;
  /** The versions to choose from; empty for an assignment without versions. */
  versions: readonly string[];
  actions?: ReactNode;
  /** Draws the view of one version; 'A' for an assignment without versions. */
  children: (version: string) => ReactNode;
};

export function PreviewWindow({
  open,
  onOpenChange,
  ...contents
}: Contents & {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const container = usePortalContainer();
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal container={container}>
        <Dialog.Backdrop className="fixed inset-0 z-40 bg-black/40" />
        <Dialog.Popup className="fixed inset-0 z-40 flex flex-col bg-background text-foreground shadow-xl outline-none sm:inset-4 sm:ring-1 sm:ring-border">
          {/* Mounted only while open, so it starts on the first version. */}
          <Content {...contents} />
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function Content({ title, versions, actions, children }: Contents) {
  const [chosen, setChosen] = useState('');
  // 'A' is what the PDF calls the only version of an assignment without any.
  const version = versions.includes(chosen) ? chosen : (versions[0] ?? 'A');
  return (
    <>
      <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-2 border-b px-4 py-3">
        <Dialog.Title className="text-lg font-semibold">{title}</Dialog.Title>
        <VersionChoice
          versions={versions}
          value={version}
          onChange={setChosen}
        />
        <div className="ms-auto flex items-center gap-2">
          {actions}
          <Dialog.Close
            render={
              <Button
                type="button"
                variant="ghost"
                size="icon"
                aria-label={`Close ${title.toLowerCase()}`}
                title={`Close ${title.toLowerCase()}`}
              />
            }
          >
            <X aria-hidden="true" />
          </Dialog.Close>
        </div>
      </div>
      <div
        className="custom-scrollbar min-h-0 flex-1 overflow-y-auto px-4 py-8 sm:px-8"
        data-testid="preview-scroll"
      >
        {children(version)}
      </div>
    </>
  );
}
