import { useEffect, useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { FileArchive, X } from 'lucide-react';
import {
  canvasImportJobQuery,
  canvasJobActive,
  dismissCanvasImport,
  startCanvasImport,
  type CanvasImportJob,
} from '@/api/canvas';
import { errorMessage } from '@/lib/error-message';
import { Button } from './ui/button';
import { VersionSelect } from './scan-version-select';

function plural(count: number, noun: string) {
  return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

function summary(job: CanvasImportJob) {
  if (job.status === 'starting' || job.status === 'running')
    return job.message || 'Importing the Canvas download…';
  if (job.status === 'failed') return job.message;
  const count = (outcome: string) =>
    (job.students ?? []).filter((row) => row.outcome === outcome).length;
  const parts = [`Canvas: ${plural(count('queued'), 'student')} added`];
  if (count('unmatched'))
    parts.push(`${count('unmatched')} to match on the Submissions page`);
  if (count('skipped')) parts.push(`${count('skipped')} skipped`);
  if ((job.skipped_files ?? []).length)
    parts.push(
      `${plural((job.skipped_files ?? []).length, 'file')} not usable`
    );
  return parts.join(' · ');
}

/**
 * Canvas's "Download Submissions" zip, read into one submission per
 * student. Students on the roster arrive already identified.
 */
export function CanvasImport({
  assignmentId,
  versions,
}: {
  assignmentId: string;
  versions: string[];
}) {
  const client = useQueryClient();
  const query = canvasImportJobQuery(assignmentId);
  const { data: job } = useQuery(query);
  const input = useRef<HTMLInputElement>(null);
  const [version, setVersion] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);

  const finished = job && !canvasJobActive(job);
  useEffect(() => {
    if (finished)
      void client.invalidateQueries({
        queryKey: ['assignments', assignmentId],
      });
  }, [finished, client, assignmentId]);

  async function choose(file: File | undefined) {
    if (!file) return;
    setBusy(true);
    setError('');
    try {
      client.setQueryData(
        query.queryKey,
        await startCanvasImport(assignmentId, file, version)
      );
    } catch (caught) {
      setError(errorMessage(caught));
    } finally {
      setBusy(false);
    }
  }

  async function dismiss() {
    try {
      await dismissCanvasImport(assignmentId);
      client.setQueryData(query.queryKey, null);
      setOpen(false);
    } catch (caught) {
      setError(errorMessage(caught));
    }
  }

  const text = error || (job && summary(job));
  const failed = Boolean(error) || job?.status === 'failed';
  const details = job
    ? [
        ...(job.students ?? [])
          .filter((row) => row.outcome !== 'queued' || row.reason)
          .map(
            (row) => `${row.student_name ?? row.canvas_name}: ${row.reason}`
          ),
        ...(job.students ?? [])
          .filter((row) => row.late && row.outcome === 'queued')
          .map(
            (row) => `${row.student_name ?? row.canvas_name}: late in Canvas`
          ),
        ...(job.skipped_files ?? []),
      ]
    : [];

  return (
    <div className="flex max-w-full flex-col items-end gap-1 text-sm">
      <div className="flex flex-wrap items-center justify-end gap-2">
        {versions.length > 1 && (
          <VersionSelect
            id="canvas-import-version"
            label="Version"
            versions={versions}
            value={version ?? ''}
            emptyLabel="Choose"
            disabled={busy || canvasJobActive(job)}
            onChange={setVersion}
          />
        )}
        <Button
          variant="outline"
          disabled={
            busy || canvasJobActive(job) || (versions.length > 1 && !version)
          }
          onClick={() => input.current?.click()}
          title="Upload the zip from Canvas: Assignment → Download Submissions"
        >
          <FileArchive aria-hidden="true" />
          {busy ? 'Uploading…' : 'Import from Canvas'}
        </Button>
        <input
          ref={input}
          type="file"
          accept=".zip,application/zip"
          className="hidden"
          aria-label="Canvas submissions download (zip)"
          onChange={(event) => {
            void choose(event.target.files?.[0]);
            event.target.value = '';
          }}
        />
      </div>
      {text && (
        <div className="flex max-w-xl items-center gap-2">
          <p
            role={failed ? 'alert' : 'status'}
            className={`wrap-anywhere ${failed ? 'text-destructive' : 'text-muted-foreground'}`}
          >
            {text}
            {details.length > 0 && (
              <>
                {' '}
                <button
                  type="button"
                  className="underline underline-offset-4"
                  onClick={() => setOpen(!open)}
                  aria-expanded={open}
                >
                  {open ? 'Hide details' : 'Details'}
                </button>
              </>
            )}
          </p>
          {finished && (
            <Button
              variant="ghost"
              size="icon"
              aria-label="Dismiss Canvas import results"
              onClick={() => void dismiss()}
            >
              <X aria-hidden="true" />
            </Button>
          )}
        </div>
      )}
      {open && details.length > 0 && (
        <ul className="max-w-xl list-disc pl-5 text-left text-muted-foreground">
          {details.map((line) => (
            <li key={line} className="wrap-anywhere">
              {line}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
