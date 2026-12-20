import { useRef, useState, type ReactNode } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { replaceTemplate } from '@/api/outline';
import { scanSetupQuery } from '@/api/scan-setup';
import type { ScanBatch, ScanMode } from '@/api/scans';
import { errorMessage } from '@/lib/error-message';
import { Button } from './ui/button';
import { Input } from './ui/input';
import { Label } from './ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from './ui/select';

const scanModes = [
  { value: 'printed', label: 'Where each paper starts' },
  { value: 'fixed', label: 'Same number of pages each' },
  { value: 'individual', label: 'Whole PDF is one submission' },
] satisfies { value: ScanMode; label: string }[];

export function ScanSplitSettings({
  assignmentId,
  batch,
  busy,
  submitLabel,
  note,
  onSubmit,
}: {
  /** Given, the form offers Where each paper starts only once the assignment
   * has its blank PDF, and lets the teacher add it right here. */
  assignmentId?: string;
  batch: ScanBatch;
  busy: boolean;
  submitLabel: string;
  note?: ReactNode;
  onSubmit: (mode: ScanMode, pages: number | null) => void;
}) {
  const client = useQueryClient();
  const setup = useQuery({
    ...scanSetupQuery(assignmentId ?? ''),
    enabled: assignmentId !== undefined,
  });
  // The versions with no blank PDF yet; none until the setup is known.
  const missing = (setup.data?.versions ?? []).filter(
    (item) => !item.template_pages
  );
  const blocked = missing.length > 0;
  const [picked, setPicked] = useState<ScanMode | null>(
    batch.mode === 'individual' || batch.mode === 'fixed' ? batch.mode : null
  );
  const mode: ScanMode =
    blocked && (picked === null || picked === 'printed')
      ? 'fixed'
      : (picked ?? 'printed');
  const [adding, setAdding] = useState(false);
  const [addError, setAddError] = useState('');
  const files = useRef<HTMLInputElement>(null);
  const addFor = useRef('');

  async function addTemplate(file: File) {
    if (!assignmentId) return;
    setAdding(true);
    setAddError('');
    try {
      await replaceTemplate(assignmentId, addFor.current, file);
      await client.invalidateQueries({
        queryKey: ['assignments', assignmentId],
      });
      setPicked('printed');
    } catch (cause) {
      setAddError(errorMessage(cause, 'Could not add the blank PDF.'));
    } finally {
      setAdding(false);
    }
  }
  const [pages, setPages] = useState(
    batch.pages_per_submission?.toString() ?? ''
  );

  return (
    <form
      className="grid gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit(mode, mode !== 'individual' && pages ? Number(pages) : null);
      }}
    >
      <div className="grid gap-2">
        <Label htmlFor={`mode-${batch.id}`}>How to split this PDF</Label>
        <Select
          items={scanModes}
          value={mode}
          disabled={busy}
          onValueChange={(value) => {
            if (
              value === 'printed' ||
              value === 'fixed' ||
              value === 'individual'
            )
              setPicked(value);
          }}
        >
          <SelectTrigger id={`mode-${batch.id}`} className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent align="start" alignItemWithTrigger={false}>
            {scanModes.map((item) => (
              <SelectItem
                key={item.value}
                value={item.value}
                disabled={item.value === 'printed' && blocked}
              >
                {item.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        {blocked && (
          <div className="grid gap-2" data-testid="needs-blank-pdf">
            <p className="text-xs text-muted-foreground">
              Where each paper starts needs the blank assignment PDF, to
              recognise page 1 of each paper.
            </p>
            <input
              ref={files}
              type="file"
              accept="application/pdf,.pdf"
              className="sr-only"
              tabIndex={-1}
              aria-hidden="true"
              onChange={(event) => {
                const file = event.target.files?.[0];
                event.target.value = '';
                if (file) void addTemplate(file);
              }}
            />
            <div className="flex flex-wrap gap-2">
              {missing.map((item) => (
                <Button
                  key={item.version}
                  type="button"
                  variant="outline"
                  className="justify-self-start"
                  disabled={busy || adding}
                  onClick={() => {
                    addFor.current = item.version;
                    files.current?.click();
                  }}
                >
                  {item.version
                    ? `Add the blank PDF for version ${item.version}…`
                    : 'Add the blank assignment PDF…'}
                </Button>
              ))}
            </div>
            {addError && (
              <p role="alert" className="text-xs text-destructive">
                {addError}
              </p>
            )}
          </div>
        )}
      </div>
      {mode !== 'individual' && (
        <div className="grid gap-2">
          <Label htmlFor={`pages-${batch.id}`}>Pages per submission</Label>
          <p className="text-xs text-muted-foreground">
            {mode === 'printed'
              ? 'A new paper starts at each page that looks like page 1 of the assignment, so a missing page moves no one else. If the pages are not recognised, the scan is split every this many pages.'
              : 'Cut exactly every this many pages. Use it when each paper is complete and in order.'}
          </p>
          <Input
            id={`pages-${batch.id}`}
            className="w-28"
            type="number"
            inputMode="numeric"
            min="1"
            max={batch.page_count}
            step="1"
            required
            value={pages}
            disabled={busy}
            onChange={(event) => setPages(event.target.value)}
          />
        </div>
      )}
      {note && <p className="text-xs text-muted-foreground">{note}</p>}
      <Button type="submit" className="justify-self-start" disabled={busy}>
        {submitLabel}
      </Button>
    </form>
  );
}
