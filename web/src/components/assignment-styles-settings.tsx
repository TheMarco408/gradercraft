/**
 * Settings → Assignment styles: the course's looks for generated assignments.
 */
import { useRef, useState } from 'react';
import { Link } from '@tanstack/react-router';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Download, FileUp, Pencil, Plus, Trash2 } from 'lucide-react';
import {
  deleteAssignmentStyle,
  assignmentStylesQuery,
  exportAssignmentStyleUrl,
  importAssignmentStyle,
  type AssignmentStyle,
} from '@/api/assignment-styles';
import { describeStyle } from '@/lib/answer-box-options';
import { errorMessage } from '@/lib/error-message';
import { ErrorAlert } from './error-alert';
import { useQuestion } from './question-dialog';
import { Button } from './ui/button';

/** The course's assignment styles: make, import, export, delete. */
export function AssignmentStylesSettings() {
  const queryClient = useQueryClient();
  const { ask, dialog: question } = useQuestion();
  const styles = useQuery(assignmentStylesQuery);
  const fileInput = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');

  async function run(action: () => Promise<string>) {
    setBusy(true);
    setError('');
    setNotice('');
    try {
      setNotice(await action());
      await queryClient.invalidateQueries({
        queryKey: assignmentStylesQuery.queryKey,
      });
    } catch (cause) {
      setError(
        errorMessage(
          cause,
          'Could not change the assignment styles. Try again.'
        )
      );
    } finally {
      setBusy(false);
    }
  }

  async function remove(style: Pick<AssignmentStyle, 'id' | 'name'>) {
    const answer = await ask({
      title: `Delete the style ${style.name}?`,
      detail: 'Assignments already made with it keep their look.',
      stay: 'Keep it',
      choices: [{ answer: 'delete', label: 'Delete style' }],
    });
    if (answer !== 'delete') return;
    await run(async () => {
      await deleteAssignmentStyle(style.id);
      return `Deleted ${style.name}.`;
    });
  }

  function upload(file: File | undefined) {
    if (!file) return;
    void run(async () => {
      const style = await importAssignmentStyle(file);
      return `Imported ${style.name}.`;
    });
  }

  return (
    <section
      className="mt-12 max-w-xl border-t pt-6"
      aria-labelledby="assignment-styles"
    >
      {question}
      <h2 id="assignment-styles" className="text-base font-semibold">
        Assignment styles
      </h2>
      <p className="mt-1 text-sm text-muted-foreground">
        How the assignments you generate look: the header of an assignment you
        already have (logo, course name, name and ID lines), and lined, grid or
        bordered answer boxes. Pick a style on an assignment's Outline page.
        Export a style to use it in another course.
      </p>
      <input
        ref={fileInput}
        type="file"
        accept=".json,application/json"
        className="hidden"
        aria-label="Import assignment style file"
        onChange={(event) => {
          upload(event.target.files?.[0]);
          event.target.value = '';
        }}
      />
      {styles.isError && <ErrorAlert className="mt-4" error={styles.error} />}
      {styles.data && styles.data.length > 0 && (
        <ul className="mt-4 divide-y border">
          {styles.data.map((style) => (
            <li key={style.id} className="flex items-center gap-2 px-3 py-2">
              <span className="grid min-w-0 flex-1">
                <span className="truncate text-sm font-medium">
                  {style.name}
                </span>
                <span className="truncate text-xs text-muted-foreground">
                  {describeStyle(style)}
                </span>
              </span>
              <Button
                variant="ghost"
                size="icon"
                aria-label={`Edit ${style.name}`}
                title="Edit"
                nativeButton={false}
                render={
                  <Link
                    to="/settings/styles/$styleId"
                    params={{ styleId: style.id }}
                  />
                }
              >
                <Pencil aria-hidden="true" />
              </Button>
              <Button
                variant="ghost"
                size="icon"
                aria-label={`Export ${style.name}`}
                title="Export"
                nativeButton={false}
                render={
                  <a href={exportAssignmentStyleUrl(style.id)} download />
                }
              >
                <Download aria-hidden="true" />
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon"
                aria-label={`Delete ${style.name}`}
                title="Delete"
                disabled={busy}
                onClick={() => void remove(style)}
              >
                <Trash2 aria-hidden="true" />
              </Button>
            </li>
          ))}
        </ul>
      )}
      {styles.data?.length === 0 && (
        <p className="mt-4 text-sm text-muted-foreground">No styles yet.</p>
      )}
      {error && <ErrorAlert className="mt-4" error={error} />}
      <div className="mt-4 flex flex-wrap items-center gap-3">
        <Button
          variant="outline"
          nativeButton={false}
          render={<Link to="/settings/styles/new" />}
        >
          <Plus aria-hidden="true" />
          New style
        </Button>
        <Button
          type="button"
          variant="outline"
          disabled={busy}
          onClick={() => fileInput.current?.click()}
        >
          <FileUp aria-hidden="true" />
          Import style file…
        </Button>
        <p role="status" className="text-sm text-muted-foreground">
          {notice}
        </p>
      </div>
    </section>
  );
}
