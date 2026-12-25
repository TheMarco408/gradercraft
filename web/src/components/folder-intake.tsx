import { useId, useState } from 'react';
import { Link, useRouter } from '@tanstack/react-router';
import { FolderOpen, LoaderCircle } from 'lucide-react';
import {
  browseFolder,
  createFromFolderKey,
  folderFile,
  scanFolder,
  type FolderContents,
  type FolderKind,
} from '@/api/folder-intake';
import { createAssignmentFromTemplate, replaceTemplate } from '@/api/outline';
import { assignmentsQuery } from '@/api/queries';
import { importRoster, previewRosterImport } from '@/api/roster';
import { uploadScan } from '@/api/scans';
import { importAssignmentStyle } from '@/api/assignment-styles';
import { useCourseChecks } from '@/hooks/use-course-checks';
import { areasAfterTemplate, startFindingAreas } from '@/lib/find-areas';
import { errorMessage } from '@/lib/error-message';
import { ErrorAlert } from './error-alert';
import { Alert, AlertDescription, AlertTitle } from './ui/alert';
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

const kindItems: { value: FolderKind; label: string }[] = [
  { value: 'blank', label: 'Blank assignment' },
  { value: 'answer_key', label: 'Answer key and rubric' },
  { value: 'scan', label: 'Student scans' },
  { value: 'roster', label: 'Roster' },
  { value: 'style', label: 'Assignment style' },
  { value: 'other', label: "Don't use" },
];

/** Kinds a folder supplies at most once; scans may be several files. */
const single: FolderKind[] = ['blank', 'answer_key', 'roster', 'style'];

const types: Record<FolderKind, string> = {
  blank: 'application/pdf',
  scan: 'application/pdf',
  roster: 'text/csv',
  answer_key: 'text/markdown',
  style: 'application/json',
  other: 'application/octet-stream',
};

/** Which kind each file is used as; changing a one-of kind clears the other file. */
export function assignKind(
  kinds: Record<string, FolderKind>,
  name: string,
  kind: FolderKind
): Record<string, FolderKind> {
  const next = { ...kinds };
  if (single.includes(kind))
    for (const [other, current] of Object.entries(next))
      if (current === kind && other !== name) next[other] = 'other';
  next[name] = kind;
  return next;
}

function fileKinds(contents: FolderContents) {
  return Object.fromEntries(
    contents.files.map((item) => [item.name, item.kind] as const)
  );
}

/**
 * Create assignment → From a folder. Shown only to the person at the
 * server's computer (`can_open_folders`): the path is read on that computer.
 */
export function FolderIntake() {
  const router = useRouter();
  const id = useId();
  const { checks } = useCourseChecks();
  const [path, setPath] = useState('');
  const [contents, setContents] = useState<FolderContents | null>(null);
  const [kinds, setKinds] = useState<Record<string, FolderKind>>({});
  const [title, setTitle] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [created, setCreated] = useState<{
    id: string;
    problems: string[];
  } | null>(null);

  async function look(folder: string) {
    const trimmed = folder.trim();
    if (!trimmed) return;
    setError('');
    setCreated(null);
    setBusy('Looking in the folder…');
    try {
      const found = await scanFolder(trimmed);
      setPath(found.path);
      setContents(found);
      setKinds(fileKinds(found));
      const blank = found.files.find((item) => item.kind === 'blank');
      setTitle(
        (current) =>
          current ||
          (blank ? (blank.name.split('/').pop() ?? '') : found.name).replace(
            /\.pdf$/i,
            ''
          )
      );
    } catch (cause) {
      setContents(null);
      setError(errorMessage(cause, 'Could not look in that folder.'));
    } finally {
      setBusy(null);
    }
  }

  async function browse() {
    setError('');
    setBusy('Choose a folder in the window that opened…');
    try {
      const chosen = await browseFolder(path.trim() || undefined);
      setBusy(null);
      if (chosen) {
        setPath(chosen);
        await look(chosen);
      }
    } catch (cause) {
      setError(errorMessage(cause, 'The folder window could not open.'));
      setBusy(null);
    }
  }

  const chosen = (kind: FolderKind) =>
    contents?.files.filter((item) => kinds[item.name] === kind) ?? [];
  const blank = chosen('blank')[0];
  const key = chosen('answer_key')[0];
  const roster = chosen('roster')[0];
  const style = chosen('style')[0];
  const scans = chosen('scan');
  const ready = Boolean(contents && (blank || key) && (key || title.trim()));

  async function create() {
    if (!contents || !ready || busy) return;
    const folder = contents.path;
    const client = router.options.context.queryClient;
    setError('');
    setBusy('Creating the assignment…');
    let assignmentId: string;
    let askAreas = false;
    // What was left out once the assignment exists: reported, not undone.
    const problems: string[] = [];
    try {
      let assignment;
      if (key) {
        const { picture_problems, ...made } = await createFromFolderKey(
          folder,
          key.name
        );
        assignment = made;
        problems.push(...picture_problems);
        // A downloaded folder has one blank assignment for each version.
        const versioned = chosen('blank').filter((item) => item.version);
        for (const template of versioned.length
          ? versioned
          : chosen('blank').slice(0, 1)) {
          setBusy('Adding the blank assignment…');
          const version = template.version ?? '';
          const outline = await replaceTemplate(
            assignment.id,
            version,
            await folderFile(folder, template.name, types.blank)
          );
          const next = await areasAfterTemplate(client, outline);
          if (next === 'find')
            await startFindingAreas(client, assignment.id, version).catch(
              () => {
                askAreas = true;
              }
            );
          else if (next === 'ask') askAreas = true;
        }
      } else {
        assignment = await createAssignmentFromTemplate(
          title.trim(),
          await folderFile(folder, blank!.name, types.blank)
        );
        if (checks?.answer_areas !== 'draw')
          await startFindingAreas(client, assignment.id, '').catch(() => {
            askAreas = true;
          });
      }
      assignmentId = assignment.id;
      client.setQueryData(assignmentsQuery.queryKey, (previous) => [
        ...(previous ?? []).filter((item) => item.id !== assignment.id),
        assignment,
      ]);
      void client.invalidateQueries({ queryKey: ['assignment-summaries'] });
    } catch (cause) {
      setError(
        errorMessage(cause, 'Could not create the assignment. Try again.')
      );
      setBusy(null);
      return;
    }

    if (style) {
      setBusy('Adding the assignment style…');
      await folderFile(folder, style.name, types.style)
        .then(importAssignmentStyle)
        .then(() =>
          client.invalidateQueries({ queryKey: ['assignment-styles'] })
        )
        .catch((cause) =>
          problems.push(
            `Style ${style.name}: ${errorMessage(cause, 'not added')}`
          )
        );
    }
    if (roster) {
      setBusy('Adding students to the roster…');
      try {
        const file = await folderFile(folder, roster.name, types.roster);
        await importRoster(file, await previewRosterImport(file));
        void client.invalidateQueries({ queryKey: ['roster'] });
      } catch (cause) {
        problems.push(
          `Roster ${roster.name}: ${errorMessage(cause, 'not added')}`
        );
      }
    }
    for (const [index, scan] of scans.entries()) {
      setBusy(`Uploading scans (${index + 1} of ${scans.length})…`);
      try {
        await uploadScan(
          assignmentId,
          await folderFile(folder, scan.name, types.scan)
        );
      } catch (cause) {
        problems.push(`Scan ${scan.name}: ${errorMessage(cause, 'not added')}`);
      }
    }
    setBusy(null);
    if (problems.length) {
      setCreated({ id: assignmentId, problems });
      return;
    }
    await router.navigate({
      to: '/assignments/$assignmentId/outline',
      params: { assignmentId },
      search: askAreas ? { areas: 'choose' } : {},
    });
  }

  return (
    <section className="grid max-w-2xl gap-5" aria-labelledby={`${id}-title`}>
      <div className="grid gap-1">
        <h2 id={`${id}-title`} className="font-medium">
          From a folder
        </h2>
        <p className="text-sm text-muted-foreground">
          Pick the folder with this assignment's files: the blank PDF, an answer
          key, a roster, student scans. It doesn't need all of them. GraderCraft
          looks at each file and suggests what it is.
        </p>
      </div>
      <form
        className="grid gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          void look(path);
        }}
      >
        <Label htmlFor={`${id}-path`} className="text-sm">
          Folder path
        </Label>
        {/* The form has no submit button. Enter in the path field looks in the typed folder (see onKeyDown). */}
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            disabled={busy !== null}
            onClick={() => void browse()}
          >
            <FolderOpen aria-hidden="true" />
            Choose folder…
          </Button>
          <Input
            id={`${id}-path`}
            value={path}
            placeholder="/Users/you/Teaching/Quiz 3"
            spellCheck={false}
            aria-describedby={`${id}-path-hint`}
            className="h-10 min-w-0 flex-1 font-mono text-sm md:text-sm"
            disabled={busy !== null}
            onChange={(event) => setPath(event.target.value)}
            onKeyDown={(event) => {
              // Enter looks in the typed folder. preventDefault stops the browser's own
              // Enter submission, so the folder is looked in once. Enter pressed while
              // the person is still composing text (for example Japanese input) is left
              // alone, so it can confirm the composed characters.
              if (event.key !== 'Enter' || event.nativeEvent.isComposing)
                return;
              event.preventDefault();
              void look(path);
            }}
          />
        </div>
        <p id={`${id}-path-hint`} className="text-sm text-muted-foreground">
          Or paste the folder's path and press Enter.
        </p>
      </form>

      {contents && (
        <div className="grid gap-4">
          {contents.files.length === 0 ? (
            <p className="text-sm text-muted-foreground">
              No PDF, CSV, Markdown or style files in this folder.
            </p>
          ) : (
            <ul
              aria-label="Files in the folder"
              className="divide-y rounded-md border"
            >
              {contents.files.map((item) => (
                <li
                  key={item.name}
                  className="flex flex-wrap items-center gap-3 px-3 py-2 text-sm"
                >
                  <span className="min-w-0 flex-1">
                    <span className="block truncate font-medium">
                      {item.name}
                    </span>
                    {item.detail && (
                      <span className="block text-muted-foreground">
                        {item.detail}
                      </span>
                    )}
                  </span>
                  <Select
                    items={kindItems}
                    value={kinds[item.name] ?? 'other'}
                    disabled={busy !== null}
                    onValueChange={(next) => {
                      if (next !== null)
                        setKinds((current) =>
                          assignKind(current, item.name, next)
                        );
                    }}
                  >
                    <SelectTrigger
                      size="sm"
                      className="w-52"
                      aria-label={`Use ${item.name} as`}
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent align="end" alignItemWithTrigger={false}>
                      {kindItems.map((option) => (
                        <SelectItem key={option.value} value={option.value}>
                          {option.label}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                </li>
              ))}
            </ul>
          )}
          {contents.truncated && (
            <p className="text-sm text-muted-foreground">
              This folder has many files; only the first 400 are listed.
            </p>
          )}
          {!key && (
            <div className="grid gap-2">
              <Label htmlFor={`${id}-title-input`} className="text-sm">
                Assignment name
              </Label>
              <Input
                id={`${id}-title-input`}
                maxLength={200}
                value={title}
                className="h-10 text-sm md:text-sm"
                disabled={busy !== null}
                onChange={(event) => setTitle(event.target.value)}
              />
            </div>
          )}
          <p className="text-sm text-muted-foreground">
            {!blank && !key
              ? 'Choose the blank assignment PDF or an answer key to create the assignment.'
              : [
                  key
                    ? 'The name, questions and rubric come from the answer key.'
                    : 'You check the answer boxes on the next page.',
                  roster &&
                    'New students are added to the course roster; no one is removed.',
                  scans.length > 0 &&
                    `${scans.length} scan file${scans.length === 1 ? '' : 's'} will be uploaded and split.`,
                ]
                  .filter(Boolean)
                  .join(' ')}
          </p>
        </div>
      )}

      {error && <ErrorAlert error={error} />}
      {created && (
        <Alert>
          <AlertTitle>
            The assignment was created, but not everything was added
          </AlertTitle>
          <AlertDescription>
            <ul className="list-disc pl-5">
              {created.problems.map((problem) => (
                <li key={problem}>{problem}</li>
              ))}
            </ul>
            <Link
              to="/assignments/$assignmentId/outline"
              params={{ assignmentId: created.id }}
              className="underline"
            >
              Open the assignment
            </Link>
          </AlertDescription>
        </Alert>
      )}

      {contents && !created && (
        <div className="flex flex-wrap items-center gap-3">
          <Button
            type="button"
            disabled={!ready || busy !== null}
            onClick={() => void create()}
          >
            {busy !== null && (
              <LoaderCircle
                className="motion-safe:animate-spin"
                aria-hidden="true"
              />
            )}
            Create assignment
          </Button>
        </div>
      )}
      {busy !== null && (
        <p role="status" className="text-sm text-muted-foreground">
          {busy}
        </p>
      )}
    </section>
  );
}
