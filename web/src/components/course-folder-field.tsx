import { useEffect, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { FolderOpen } from 'lucide-react';
import { browseFolder } from '@/api/folder-intake';
import { folderCheckQuery, suggestedFolderQuery } from '@/api/course-storage';
import { serverInfoQuery } from '@/api/server';
import type { CourseDraft } from '@/lib/course-draft';
import { errorMessage } from '@/lib/error-message';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';

function useDebounced<T>(value: T, ms = 300) {
  const [shown, setShown] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setShown(value), ms);
    return () => clearTimeout(timer);
  }, [value, ms]);
  return shown;
}

/** What a chosen folder is checked for: a problem blocks, a warning does not. */
export function useFolderCheck(path: string | null, workspaceId?: string) {
  const check = useQuery({
    ...folderCheckQuery(
      path ?? '',
      workspaceId ? 'move' : 'course',
      workspaceId
    ),
    enabled: Boolean(path),
  });
  return path ? check.data : undefined;
}

export function FolderNotes({
  problem,
  warning,
}: {
  problem?: string | null;
  warning?: string | null;
}) {
  return (
    <>
      {problem && (
        <p role="alert" className="text-sm text-destructive">
          {problem}
        </p>
      )}
      {!problem && warning && (
        <p role="status" className="text-sm text-amber-700 dark:text-amber-400">
          {warning}
        </p>
      )}
    </>
  );
}

/**
 * Create course: where the course's folder goes, with Change… Only the person
 * at the server's computer sees it; everyone else gets the default.
 */
export function CourseFolderField({
  draft,
  folder,
  onFolder,
  readOnly,
}: {
  draft: CourseDraft;
  /** The folder the teacher chose, or null for the default. */
  folder: string | null;
  onFolder: (folder: string | null) => void;
  readOnly: boolean;
}) {
  const server = useQuery(serverInfoQuery);
  const typed = useDebounced({
    number: draft.number.trim(),
    name: draft.name.trim(),
    term: draft.term,
    year: draft.year,
  });
  const suggested = useQuery({
    ...suggestedFolderQuery(typed),
    enabled: Boolean(server.data?.can_open_folders),
  });
  const check = useFolderCheck(folder);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  if (!server.data?.can_open_folders) return null;

  async function change() {
    setError('');
    setBusy(true);
    try {
      const chosen = await browseFolder(
        folder ?? suggested.data?.path,
        'course'
      );
      if (chosen) onFolder(chosen);
    } catch (cause) {
      setError(errorMessage(cause, 'The folder window could not open.'));
    } finally {
      setBusy(false);
    }
  }

  const shown = folder ?? suggested.data?.folder ?? '…';
  return (
    <div className="grid gap-1.5" data-testid="course-folder">
      <Label>Course folder</Label>
      <div className="flex items-center gap-2">
        <p className="min-w-0 flex-1 rounded-md border bg-muted/40 px-3 py-2 text-sm break-all">
          {shown}
        </p>
        <Button
          type="button"
          variant="outline"
          disabled={readOnly || busy}
          onClick={() => void change()}
        >
          <FolderOpen aria-hidden="true" />
          Change…
        </Button>
        {folder && (
          <Button
            type="button"
            variant="ghost"
            disabled={readOnly}
            onClick={() => onFolder(null)}
          >
            Use default
          </Button>
        )}
      </div>
      <FolderNotes problem={check?.problem} warning={check?.warning} />
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}
