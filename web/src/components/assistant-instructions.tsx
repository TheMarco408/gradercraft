/**
 * How a teacher starts their own AI assistant in a folder GraderCraft made for
 * it: the folder, a command for each kind of assistant, and what to say. Used
 * by the AI assistant page and by Create assignment.
 */
import { useState } from 'react';
import { Check, Copy } from 'lucide-react';
import { Button } from '@/components/ui/button';

/** Copy text, and say so on the button for a moment. */
export function CopyButton({ text, label }: { text: string; label: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <Button
      variant="outline"
      size="sm"
      onClick={() => {
        void navigator.clipboard.writeText(text).then(() => {
          setCopied(true);
          window.setTimeout(() => setCopied(false), 1500);
        });
      }}
    >
      {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
      {copied ? 'Copied' : label}
    </Button>
  );
}

/** Where to start each kind of assistant so that it works in `folder`. */
export function OpenInstructions({
  folder,
  prompt,
}: {
  folder: string;
  prompt: string;
}) {
  const quoted = `'${folder.replaceAll("'", "'\\''")}'`;
  return (
    <div className="mt-3 space-y-3 text-sm">
      <p>
        Open your AI assistant <strong>in this folder</strong>, never in the
        workspace:
      </p>
      <div className="flex flex-wrap items-center gap-2">
        <code className="min-w-0 rounded-sm bg-muted px-2 py-1 [overflow-wrap:anywhere]">
          {folder}
        </code>
        <CopyButton text={folder} label="Copy path" />
      </div>
      <pre className="overflow-x-auto rounded-sm bg-muted px-3 py-2 text-xs">
        {`Claude Code:  cd ${quoted} && claude\nCodex:        cd ${quoted} && codex\nGemini CLI:   cd ${quoted} && gemini`}
      </pre>
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-muted-foreground">Then say:</span>
        <span className="min-w-0 flex-1">{prompt}</span>
        <CopyButton text={prompt} label="Copy prompt" />
      </div>
    </div>
  );
}
