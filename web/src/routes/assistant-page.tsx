import { useId, useState, type ReactNode } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, Copy, LoaderCircle } from 'lucide-react';
import {
  acceptFix,
  assistantQuery,
  deleteAllCopies,
  deleteCopy,
  dismissFix,
  makeCopy,
  makeKeyFolder,
  mergeCopy,
  mergePreviewQuery,
  storeKeyFolder,
  suggestionsQuery,
  type AssistantCopy,
  type AssistantOverview,
  type KeyFileChoice,
} from '@/api/assistant';
import { ErrorAlert } from '@/components/error-alert';
import { GradingDoneCopies } from '@/components/grading-done-copies';
import { PageHeading } from '@/components/page-heading';
import { SteadyLabel } from '@/components/steady-label';
import { useUnfencedConfirm } from '@/components/unfenced-confirm';
import { Button } from '@/components/ui/button';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { formatSize } from '@/lib/format-size';
import { assistantRoute } from '@/router';

/** Copy text, and say so on the button for a moment. */
function CopyButton({ text, label }: { text: string; label: string }) {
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

function Busy({
  busy,
  idle,
  working,
}: {
  busy: boolean;
  idle: string;
  working: string;
}) {
  return (
    <SteadyLabel
      busy={busy}
      idle={idle}
      working={
        <>
          <LoaderCircle
            aria-hidden="true"
            className="motion-safe:animate-spin"
          />
          {working}
        </>
      }
    />
  );
}

function Lines({ lines }: { lines: string[] }) {
  return (
    <div role="status" className="mt-3 space-y-1 text-sm whitespace-pre-wrap">
      {lines.filter(Boolean).map((line, index) => (
        <p key={index}>{line}</p>
      ))}
    </div>
  );
}

/** Where to start each kind of assistant so that it works in `folder`. */
function OpenInstructions({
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

/**
 * Whether a change to the answer key goes into the assignment's qa.md too.
 * Left to the teacher, with no default: writing grades to files never
 * carries the key, so the two would otherwise part ways unnoticed.
 */
function KeyFileChoiceField({
  keyFile,
  value,
  onChange,
}: {
  keyFile: string;
  value: KeyFileChoice | null;
  onChange: (value: KeyFileChoice) => void;
}) {
  const name = useId();
  const options: [KeyFileChoice, ReactNode][] = [
    ['update', 'Update qa.md too'],
    ['leave', 'Workspace only'],
  ];
  return (
    <fieldset className="mt-3 text-sm">
      <legend className="text-muted-foreground">
        This answer key also lives in{' '}
        <code className="[overflow-wrap:anywhere]">{keyFile}</code>. Should an
        accepted change go there too?
      </legend>
      <div className="mt-2 flex flex-wrap gap-4">
        {options.map(([option, label]) => (
          <label key={option} className="inline-flex items-center gap-2">
            <input
              type="radio"
              name={name}
              checked={value === option}
              onChange={() => onChange(option)}
            />
            {label}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

function Suggestions({
  assignmentId,
  copy,
  overview,
  keyFile,
  setKeyFile,
}: {
  assignmentId: string;
  copy: AssistantCopy;
  overview: AssistantOverview;
  keyFile: KeyFileChoice | null;
  setKeyFile: (value: KeyFileChoice) => void;
}) {
  const queryClient = useQueryClient();
  const query = useQuery(suggestionsQuery(assignmentId, copy.name));
  const [lines, setLines] = useState<string[]>([]);
  const decide = useMutation({
    mutationFn: ({ id, accept }: { id: string; accept: boolean }) =>
      accept
        ? acceptFix(assignmentId, copy.name, id, keyFile)
        : dismissFix(assignmentId, copy.name, id),
    onSuccess: async (result) => {
      setLines(result.lines);
      await queryClient.invalidateQueries({
        queryKey: ['assignments', assignmentId],
      });
    },
  });
  const choiceNeeded = Boolean(overview.key_file) && keyFile === null;
  if (query.isError)
    return (
      <ErrorAlert
        title="The suggestions could not be read."
        error={query.error}
      />
    );
  const found = query.data ?? [];
  return (
    <div className="mt-4 border-t pt-4">
      <h4 className="text-sm font-semibold">
        Fixes it suggested to the answer key
      </h4>
      {found.length === 0 ? (
        <p className="mt-1 text-sm text-muted-foreground">None yet.</p>
      ) : (
        <>
          {overview.key_file && (
            <KeyFileChoiceField
              keyFile={overview.key_file}
              value={keyFile}
              onChange={setKeyFile}
            />
          )}
          <ul className="mt-3 space-y-3">
            {found.map((item) => (
              <li key={item.id} className="text-sm">
                <p>
                  <strong>{item.id}</strong> {item.kind} · {item.question}
                  {item.version && ` (version ${item.version})`}: {item.message}
                </p>
                {item.fix && (
                  <p className="text-muted-foreground">{item.fix}</p>
                )}
                {item.decision ? (
                  <p className="text-muted-foreground">{item.decision}</p>
                ) : (
                  <div className="mt-1 flex gap-2">
                    <Button
                      size="sm"
                      disabled={
                        !item.fixable || choiceNeeded || decide.isPending
                      }
                      title={
                        !item.fixable
                          ? 'No fix to apply: read it and change the key yourself.'
                          : choiceNeeded
                            ? 'Choose above whether qa.md follows first.'
                            : undefined
                      }
                      onClick={() =>
                        decide.mutate({ id: item.id, accept: true })
                      }
                    >
                      Accept
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={decide.isPending}
                      onClick={() =>
                        decide.mutate({ id: item.id, accept: false })
                      }
                    >
                      Dismiss
                    </Button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        </>
      )}
      {decide.isError && (
        <ErrorAlert
          className="mt-3"
          title="Not applied."
          error={decide.error}
        />
      )}
      <Lines lines={lines} />
    </div>
  );
}

function CopyCard({
  assignmentId,
  copy,
  overview,
  keyFile,
  setKeyFile,
  onMerged,
}: {
  assignmentId: string;
  copy: AssistantCopy;
  overview: AssistantOverview;
  keyFile: KeyFileChoice | null;
  setKeyFile: (value: KeyFileChoice) => void;
  /** A merge may delete this card's copy, so its lines are shown by the page. */
  onMerged: (lines: string[]) => void;
}) {
  const queryClient = useQueryClient();
  const rubrics = copy.purpose === 'rubrics';
  const [armed, setArmed] = useState(false);
  const preview = useQuery({
    ...mergePreviewQuery(assignmentId, copy.name),
    enabled: !rubrics,
    retry: false,
  });
  const hasResults =
    copy.graded_by_agent > 0 ||
    (preview.data ? preview.data.grades + preview.data.readings > 0 : false);
  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: ['assignments', assignmentId] });
  const merge = useMutation({
    mutationFn: () => mergeCopy(assignmentId, copy.name),
    onSuccess: async (result) => {
      onMerged(result.lines);
      await refresh();
    },
  });
  const remove = useMutation({
    mutationFn: () => deleteCopy(assignmentId, copy.name),
    onSuccess: refresh,
  });
  return (
    <section className="rounded-sm border p-4">
      <h3 className="font-semibold [overflow-wrap:anywhere]">
        {copy.name}{' '}
        <span className="font-normal text-muted-foreground">
          · {rubrics ? 'drafting rubrics' : 'reading and grading'} ·{' '}
          {formatSize(copy.size_bytes)}
        </span>
      </h3>
      <p className="mt-1 text-sm text-muted-foreground">
        {rubrics
          ? `${copy.students} student(s); it grades nothing, and its drafts arrive as suggestions below.`
          : `${copy.students} student(s): ${copy.ungraded} answer(s) still to grade, ${copy.graded_by_agent} graded by your assistant. It also reads handwritten answers.`}
      </p>
      <OpenInstructions
        folder={copy.path}
        prompt={rubrics ? overview.prompts.rubrics : overview.prompts.grading}
      />
      <details className="mt-3 text-sm">
        <summary className="cursor-pointer">
          Claude Desktop, ChatGPT or another chat app (MCP)
        </summary>
        <p className="mt-2 text-muted-foreground">
          The safest way: the assistant then has no file access at all. Paste
          the part for your app.
        </p>
        <pre className="mt-2 max-h-64 overflow-auto rounded-sm bg-muted px-3 py-2 text-xs whitespace-pre-wrap">
          {copy.mcp_setup}
        </pre>
        <CopyButton text={copy.mcp_setup} label="Copy MCP setup" />
      </details>
      <div className="mt-4 flex flex-wrap gap-2">
        {!rubrics && (
          <Button
            disabled={!hasResults || merge.isPending}
            title={
              hasResults
                ? undefined
                : 'The assistant has not finished anything yet.'
            }
            onClick={() => merge.mutate()}
          >
            <Busy
              busy={merge.isPending}
              idle="Merge results"
              working="Merging…"
            />
          </Button>
        )}
        <Button
          variant={armed ? 'danger' : 'destructive'}
          disabled={remove.isPending}
          onClick={() => (armed ? remove.mutate() : setArmed(true))}
          onBlur={() => setArmed(false)}
        >
          {armed ? 'Really delete the copy?' : 'Delete copy'}
        </Button>
      </div>
      {!rubrics && preview.data && hasResults && (
        <>
          <Lines lines={preview.data.lines} />
          <p className="mt-2 text-sm text-muted-foreground">
            Results are saved as AI grades and readings for you to check while
            grading. An answer you changed since the copy was made is never
            overwritten: the assistant&apos;s grade waits as a change request.
          </p>
        </>
      )}
      {remove.isError && (
        <ErrorAlert
          className="mt-3"
          title="The copy was not deleted."
          error={remove.error}
        />
      )}
      {merge.isError && (
        <ErrorAlert
          className="mt-3"
          title="Nothing was merged."
          error={merge.error}
        />
      )}
      <Suggestions
        assignmentId={assignmentId}
        copy={copy}
        overview={overview}
        keyFile={keyFile}
        setKeyFile={setKeyFile}
      />
    </section>
  );
}

function AnswerKeySection({
  assignmentId,
  overview,
  keyFile,
  setKeyFile,
}: {
  assignmentId: string;
  overview: AssistantOverview;
  keyFile: KeyFileChoice | null;
  setKeyFile: (value: KeyFileChoice) => void;
}) {
  const queryClient = useQueryClient();
  const folder = overview.key_folders[0];
  const [replace, setReplace] = useState(false);
  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: ['assignments', assignmentId] });
  const make = useMutation({
    mutationFn: (confirmed: boolean) => makeKeyFolder(assignmentId, confirmed),
    onSuccess: refresh,
  });
  const fence = useUnfencedConfirm(overview.assistant_fenced);
  const store = useMutation({
    mutationFn: () =>
      storeKeyFolder(assignmentId, folder.name, keyFile, replace),
    onSuccess: async () => {
      setReplace(false);
      await refresh();
    },
    onError: (error) => {
      // The key changed since the folder was made: a second press stores it anyway.
      if (error.message.includes('on purpose')) setReplace(true);
    },
  });
  const choiceNeeded = Boolean(overview.key_file) && keyFile === null;
  return (
    <section className="rounded-sm border p-4">
      <h2 className="font-semibold">The answer key</h2>
      <p className="mt-1 text-sm text-muted-foreground">
        {overview.unanswered > 0
          ? `${overview.unanswered} question(s) have no answer yet. `
          : ''}
        Your assistant fills or corrects the key in its own folder beside the
        workspace, with no student work in it, and checks it before you store
        it.
      </p>
      {folder ? (
        <>
          <OpenInstructions
            folder={folder.path}
            prompt={overview.prompts.key}
          />
          {overview.key_file && (
            <KeyFileChoiceField
              keyFile={overview.key_file}
              value={keyFile}
              onChange={setKeyFile}
            />
          )}
          <Button
            className="mt-4"
            disabled={!folder.has_key || choiceNeeded || store.isPending}
            onClick={() => store.mutate()}
          >
            <Busy
              busy={store.isPending}
              idle={replace ? 'Store it anyway' : 'Store the key it wrote'}
              working="Storing…"
            />
          </Button>
          {store.isError && (
            <ErrorAlert
              className="mt-3"
              title="The key was not stored."
              error={store.error}
            />
          )}
          {store.isSuccess && <Lines lines={store.data.lines} />}
        </>
      ) : (
        <Button
          className="mt-4"
          disabled={make.isPending}
          onClick={() => fence.ask((confirmed) => make.mutate(confirmed))}
        >
          <Busy
            busy={make.isPending}
            idle="Give the key to my assistant"
            working="Making its folder…"
          />
        </Button>
      )}
      {make.isError && (
        <ErrorAlert
          className="mt-3"
          title="Nothing was given to the assistant."
          error={make.error}
        />
      )}
      {fence.dialog}
    </section>
  );
}

export default function AssistantPage() {
  const { assignment, overview: initial } = assistantRoute.useLoaderData();
  const queryClient = useQueryClient();
  const { data: overview } = useQuery({
    ...assistantQuery(assignment.id),
    initialData: initial,
  });
  // Asked once for the page, on the first change to the key.
  const [keyFile, setKeyFile] = useState<KeyFileChoice | null>(null);
  // What a merge or a delete said; a merged copy may be gone by now.
  const [notes, setNotes] = useState<string[]>([]);
  const [confirmingAll, setConfirmingAll] = useState(false);
  // On a system where the assistant is not fenced, the teacher is warned
  // and must confirm before a copy is made.
  const fence = useUnfencedConfirm(overview.assistant_fenced);
  const prepare = (purpose: 'grading' | 'rubrics') =>
    fence.ask((confirmed) => make.mutate({ purpose, confirmed }));
  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: ['assignments', assignment.id] });
  const make = useMutation({
    mutationFn: ({
      purpose,
      confirmed,
    }: {
      purpose: 'grading' | 'rubrics';
      confirmed: boolean;
    }) => makeCopy(assignment.id, purpose, confirmed),
    onSuccess: () => {
      setNotes([]);
      return queryClient.invalidateQueries({
        queryKey: assistantQuery(assignment.id).queryKey,
      });
    },
  });
  const removeAll = useMutation({
    mutationFn: () => deleteAllCopies(assignment.id),
    onSuccess: async (result) => {
      setConfirmingAll(false);
      setNotes(result.lines);
      await refresh();
    },
  });
  return (
    <>
      <PageHeading
        title="AI assistant"
        description="Your own assistant (Claude, ChatGPT, Codex, …) works in a copy beside the workspace with no names, IDs or scans. Nothing it does reaches your grades until you merge it back."
      />
      <div className="grid max-w-3xl gap-6">
        <p className="text-sm">
          <strong>{overview.title}</strong> · {overview.submission_count}{' '}
          submission(s)
          {overview.rubric_gaps > 0 &&
            ` · ${overview.rubric_gaps} written question(s) without partial credit`}
          . Copies go to{' '}
          <code className="[overflow-wrap:anywhere]">
            {overview.output_dir}
          </code>
          . Use the account your school approved if it has one; on a personal
          plan, turn off training on your data first.
        </p>
        <div className="flex flex-wrap items-center gap-2">
          {overview.can_grade && (
            <Button
              disabled={make.isPending}
              onClick={() => prepare('grading')}
            >
              <Busy
                busy={make.isPending && make.variables?.purpose === 'grading'}
                idle="Prepare for your assistant"
                working="Checking every answer image…"
              />
            </Button>
          )}
          {overview.can_draft_rubrics && (
            <Button
              variant="outline"
              disabled={make.isPending}
              onClick={() => prepare('rubrics')}
            >
              <Busy
                busy={make.isPending && make.variables?.purpose === 'rubrics'}
                idle="Also prepare a copy for drafting rubrics"
                working="Checking every answer image…"
              />
            </Button>
          )}
          {overview.copies.length > 0 && (
            <Button
              variant="outline"
              disabled={removeAll.isPending}
              onClick={() => setConfirmingAll(true)}
            >
              Delete all copies ({formatSize(overview.copies_size_bytes)})
            </Button>
          )}
        </div>
        <p className="text-sm text-muted-foreground">
          One copy is enough: your assistant reads the handwritten answers and
          grades them. Open it in the copy&apos;s folder, paste the prompt, then
          press Merge results.
        </p>
        {make.isPending && (
          <p role="status" className="text-sm text-muted-foreground">
            Every answer picture is searched for names and IDs first. For a
            whole class this can take several minutes. Keep this page open.
          </p>
        )}
        {make.isError && (
          <ErrorAlert title="No copy was made." error={make.error} />
        )}
        {removeAll.isError && (
          <ErrorAlert
            title="The copies were not deleted."
            error={removeAll.error}
          />
        )}
        {notes.length > 0 && <Lines lines={notes} />}
        <GradingDoneCopies assignmentId={assignment.id} />
        {overview.copies.map((copy) => (
          <CopyCard
            key={copy.name}
            assignmentId={assignment.id}
            copy={copy}
            overview={overview}
            keyFile={keyFile}
            setKeyFile={setKeyFile}
            onMerged={setNotes}
          />
        ))}
        <AlertDialog open={confirmingAll} onOpenChange={setConfirmingAll}>
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>Delete all copies?</AlertDialogTitle>
              <AlertDialogDescription>
                This deletes {overview.copies.length} cop
                {overview.copies.length === 1 ? 'y' : 'ies'} (
                {formatSize(overview.copies_size_bytes)}). Results that are not
                merged yet are lost.
              </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel disabled={removeAll.isPending}>
                Keep them
              </AlertDialogCancel>
              <AlertDialogAction
                disabled={removeAll.isPending}
                onClick={(event) => {
                  event.preventDefault();
                  removeAll.mutate();
                }}
              >
                Delete all copies
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
        {fence.dialog}
        <AnswerKeySection
          assignmentId={assignment.id}
          overview={overview}
          keyFile={keyFile}
          setKeyFile={setKeyFile}
        />
      </div>
    </>
  );
}
