/**
 * The Create assignment page: start from a folder or a PDF, have an AI
 * assistant copy a PDF, or write the questions. An unfinished written assignment is offered again first.
 */
import {
  useEffect,
  useId,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from 'react';
import { Link, useRouter } from '@tanstack/react-router';
import { useQuery } from '@tanstack/react-query';
import { Bot, FileText, FileUp, LoaderCircle, PencilLine } from 'lucide-react';
import { authQuery } from '@/api/auth';
import { newAssignmentFoldersQuery } from '@/api/new-assignment-folders';
import { serverInfoQuery } from '@/api/server';
import { CopyPdfWithAssistant } from '@/components/copy-pdf-with-assistant';
import { DraftOffer } from '@/components/draft-offer';
import {
  NewAssignmentDraftKeeper,
  newAssignmentDraftKey,
  readDraftText,
  readNewAssignmentDraft,
  removeNewAssignmentDraft,
  subscribeToDrafts,
} from '@/lib/new-assignment-draft';
import { FolderIntake } from '@/components/folder-intake';
import { createAssignmentFromTemplate } from '@/api/outline';
import { assignmentsQuery } from '@/api/queries';
import { updateScanSetup, type CheckSplitsChoice } from '@/api/scan-setup';
import {
  CREATE_INSTRUCTORS_ONLY,
  useCanCreateAssignment,
} from '@/hooks/use-can-create-assignment';
import { useCourseChecks } from '@/hooks/use-course-checks';
import { startFindingAreas } from '@/lib/find-areas';
import { MAX_PAGES_PER_STUDENT, checksText } from '@/lib/scan-setup';
import { errorMessage } from '@/lib/error-message';
import { newAssignmentRoute } from '@/router';
import { AssignmentEditor } from '@/components/assignment-editor';
import { ErrorAlert } from '@/components/error-alert';
import { FileUpload } from '@/components/file-upload';
import { PageHeading } from '@/components/page-heading';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

/** The page for creating an assignment. A grader is told only instructors
 * can, instead of being shown forms the server would refuse. */
export default function NewAssignmentPage() {
  const { write } = newAssignmentRoute.useSearch();
  const canCreate = useCanCreateAssignment();
  const userId = useQuery(authQuery).data?.user?.id;
  const draftKey = newAssignmentDraftKey(userId);
  // Set by "Continue your draft", so the editor opens without asking again.
  const [continuing, setContinuing] = useState(false);
  if (!canCreate)
    return (
      <PageHeading
        title="Create assignment"
        description={CREATE_INSTRUCTORS_ONLY}
      />
    );
  return write ? (
    <Writing
      key={draftKey}
      draftKey={draftKey}
      continuing={continuing}
      onOpened={() => setContinuing(false)}
    />
  ) : (
    <StartPage draftKey={draftKey} onContinue={() => setContinuing(true)} />
  );
}

/** The editor, after asking what to do with a kept draft. It decides once,
 * when opened: the draft it then writes itself must not bring the offer up. */
function Writing({
  draftKey,
  continuing,
  onOpened,
}: {
  draftKey: string;
  continuing: boolean;
  onOpened: () => void;
}) {
  const [state, setState] = useState(() => {
    const draft = readNewAssignmentDraft(draftKey);
    return draft && !continuing
      ? { draft }
      : { keeper: new NewAssignmentDraftKeeper(draftKey, draft) };
  });
  // The wish to continue is used up, so a later visit asks again.
  useEffect(() => onOpened(), []); // eslint-disable-line react-hooks/exhaustive-deps
  if (state.keeper) return <AssignmentEditor keeper={state.keeper} />;
  return (
    <div className="gc-colored-buttons custom-scrollbar min-h-0 flex-1 overflow-y-auto pb-8">
      <PageHeading title="Create assignment" />
      <DraftOffer
        draft={state.draft}
        onContinue={() =>
          setState({
            keeper: new NewAssignmentDraftKeeper(
              draftKey,
              readNewAssignmentDraft(draftKey)
            ),
          })
        }
        onStartOver={() => {
          removeNewAssignmentDraft(draftKey);
          setState({ keeper: new NewAssignmentDraftKeeper(draftKey) });
        }}
      />
    </div>
  );
}

/** The ways to start: a folder, a blank PDF, a PDF the teacher's AI assistant
 * copies, or writing the questions. A folder is only for the person at the
 * server's computer, and the assistant only for the course's owner there. */
function StartPage({
  draftKey,
  onContinue,
}: {
  draftKey: string;
  onContinue: () => void;
}) {
  const router = useRouter();
  // Read through the store, so the editor's last words, stored as it closed,
  // are seen.
  const stored = useSyncExternalStore(subscribeToDrafts, () =>
    readDraftText(draftKey)
  );
  const draft = stored === null ? null : readNewAssignmentDraft(draftKey);
  /** Open the kept draft in the editor. */
  const openDraft = () => {
    onContinue();
    void router.navigate({
      to: '/assignments/new',
      search: { write: true },
    });
  };
  const offer = draft && (
    <DraftOffer
      draft={draft}
      onContinue={openDraft}
      onStartOver={() => removeNewAssignmentDraft(draftKey)}
    />
  );
  const info = useQuery(serverInfoQuery);
  const folders = info.data?.can_open_folders === true;
  // The server gives this list to the course's owner only, so anyone else
  // is not shown the way that needs it.
  const assistant = useQuery({
    ...newAssignmentFoldersQuery,
    enabled: folders,
    retry: false,
  });
  // The way that is open below the buttons.
  const [way, setWay] = useState<'upload' | 'assistant' | null>(null);
  const toggle = (next: 'upload' | 'assistant') =>
    setWay((open) => (open === next ? null : next));
  const pdfs = assistant.data?.folders.length ?? 0;
  if (!folders) return <TemplateForm offer={offer} />;
  return (
    <div className="gc-colored-buttons custom-scrollbar min-h-0 flex-1 overflow-y-auto pb-8">
      <PageHeading
        title="Create assignment"
        description="Start from a folder of this assignment's files, a blank PDF, or questions you write here."
      />
      {offer}
      <FolderIntake />
      <div className="mt-10 grid max-w-2xl gap-3 border-t pt-6">
        <h2 className="font-medium">Or start another way</h2>
        <div className="flex flex-wrap gap-3">
          <Button
            variant="outline"
            data-tone="blue"
            aria-expanded={way === 'upload'}
            onClick={() => toggle('upload')}
          >
            <FileUp aria-hidden="true" />
            Upload a PDF
          </Button>
          {assistant.data && (
            <Button
              variant="outline"
              aria-expanded={way === 'assistant'}
              onClick={() => toggle('assistant')}
            >
              <Bot aria-hidden="true" />
              Copy a PDF with your AI assistant
            </Button>
          )}
          <Button
            variant="outline"
            data-tone="green"
            render={<Link to="/assignments/new" search={{ write: true }} />}
          >
            <PencilLine aria-hidden="true" />
            Write questions
          </Button>
        </div>
        {pdfs > 0 && way !== 'assistant' && (
          <p className="text-sm text-muted-foreground">
            You gave your assistant {pdfs} {pdfs === 1 ? 'PDF' : 'PDFs'}.
          </p>
        )}
      </div>
      {way === 'upload' && (
        <div className="mt-6">
          <TemplateForm embedded />
        </div>
      )}
      {way === 'assistant' && assistant.data && (
        <CopyPdfWithAssistant
          given={assistant.data}
          draftKey={draftKey}
          draft={draft}
          onOpen={openDraft}
        />
      )}
    </div>
  );
}

/** Creating from a blank PDF. `offer` is shown under the page's heading. */
function TemplateForm({
  embedded = false,
  offer,
}: {
  embedded?: boolean;
  offer?: ReactNode;
}) {
  const router = useRouter();
  const [title, setTitle] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [percent, setPercent] = useState<number | null>(null);
  const [error, setError] = useState('');
  const { checks, admin } = useCourseChecks();
  const [areas, setAreas] = useState<'find' | 'draw' | null>(null);
  const areaChoice =
    areas ?? (checks?.answer_areas === 'draw' ? 'draw' : 'find');
  const [pages, setPages] = useState('');
  const [splitChecks, setSplitChecks] = useState<CheckSplitsChoice | 'course'>(
    'course'
  );
  const id = useId();
  const pagesCount = pages.trim() ? Number(pages) : null;
  const pagesInvalid =
    pagesCount !== null &&
    (!Number.isInteger(pagesCount) ||
      pagesCount < 1 ||
      pagesCount > MAX_PAGES_PER_STUDENT);

  function choose(files: File[]) {
    const chosen = files[0];
    if (!chosen) return;
    if (!chosen.name.toLowerCase().endsWith('.pdf')) {
      setError('Choose a PDF file.');
      return;
    }
    setError('');
    setFile(chosen);
    if (!title.trim()) setTitle(chosen.name.replace(/\.pdf$/i, ''));
  }

  async function create() {
    if (!file || !title.trim() || percent !== null || pagesInvalid) return;
    setError('');
    setPercent(0);
    try {
      const assignment = await createAssignmentFromTemplate(
        title.trim(),
        file,
        setPercent
      );
      const client = router.options.context.queryClient;
      client.setQueryData(assignmentsQuery.queryKey, (previous) => [
        ...(previous ?? []).filter((item) => item.id !== assignment.id),
        assignment,
      ]);
      void client.invalidateQueries({ queryKey: ['assignment-summaries'] });
      // The rest of creation. A step that fails leaves the
      // assignment as made, and the Outline page offers it again.
      let fallback = false;
      if (admin && (pagesCount !== null || splitChecks !== 'course')) {
        await updateScanSetup(assignment.id, {
          ...(pagesCount !== null
            ? { pages_per_student: { '': pagesCount } }
            : {}),
          ...(splitChecks !== 'course' ? { check_splits: splitChecks } : {}),
        }).catch(() => undefined);
      }
      if (areaChoice === 'find') {
        await startFindingAreas(client, assignment.id, '').catch(() => {
          fallback = true;
        });
      }
      await router.navigate({
        to: '/assignments/$assignmentId/outline',
        params: { assignmentId: assignment.id },
        search: fallback ? { areas: 'choose' } : {},
      });
    } catch (cause) {
      setError(
        errorMessage(cause, 'Could not create the assignment. Try again.')
      );
      setPercent(null);
    }
  }

  const description =
    "Upload the blank PDF students write on. GraderCraft finds or you draw a box around each answer, and each student's answers are cut out of their scan for grading.";
  return (
    <div
      className={
        embedded
          ? 'gc-colored-buttons grid gap-4'
          : 'gc-colored-buttons custom-scrollbar min-h-0 flex-1 overflow-y-auto pb-8'
      }
    >
      {embedded ? (
        <p className="max-w-2xl text-sm text-muted-foreground">{description}</p>
      ) : (
        <PageHeading title="Create assignment" description={description} />
      )}
      {offer}
      <form
        className="grid max-w-2xl gap-6"
        onSubmit={(event) => {
          event.preventDefault();
          void create();
        }}
      >
        <div className="grid gap-2">
          <Label htmlFor="assignment-title" className="text-sm">
            Assignment name
          </Label>
          <Input
            id="assignment-title"
            required
            maxLength={200}
            value={title}
            placeholder="Midterm 1"
            className="h-10 text-sm md:text-sm"
            onChange={(event) => setTitle(event.target.value)}
          />
        </div>
        <FileUpload
          title="Template PDF"
          description={
            file
              ? `${file.name} · ${(file.size / 1024 / 1024).toFixed(1)} MB`
              : 'Drop the assignment PDF here. It should be the same layout students receive.'
          }
          buttonLabel={file ? 'Choose a different PDF' : 'Select PDF'}
          inputLabel="Template PDF"
          accept=".pdf,application/pdf"
          disabled={percent !== null}
          onFiles={choose}
        >
          {file && (
            <p className="mt-3 flex items-center gap-2 text-sm">
              <FileText
                className="size-4 text-muted-foreground"
                aria-hidden="true"
              />
              <span className="truncate">{file.name}</span>
            </p>
          )}
        </FileUpload>
        <fieldset className="grid gap-2" disabled={percent !== null}>
          <legend className="mb-1 text-sm font-medium">Answer areas</legend>
          {(
            [
              [
                'find',
                'Find them for me',
                'GraderCraft reads the template and draws a box for each answer. You check them next.',
              ],
              [
                'draw',
                "I'll draw them",
                'You draw each box on the template next.',
              ],
            ] as const
          ).map(([value, label, hint]) => (
            <label key={value} className="flex items-start gap-2 text-sm">
              <input
                type="radio"
                name={`${id}-areas`}
                value={value}
                className="mt-1"
                checked={areaChoice === value}
                onChange={() => setAreas(value)}
              />
              <span>
                {label}
                <span className="block text-muted-foreground">{hint}</span>
              </span>
            </label>
          ))}
        </fieldset>
        {admin && (
          <>
            <div className="grid gap-2">
              <Label htmlFor={`${id}-pages`} className="text-sm">
                Pages each student hands in
              </Label>
              <Input
                id={`${id}-pages`}
                type="number"
                min="1"
                max={MAX_PAGES_PER_STUDENT}
                step="1"
                value={pages}
                placeholder="Same as the PDF"
                aria-invalid={pagesInvalid || undefined}
                className="h-10 w-40 text-sm tabular-nums md:text-sm"
                onChange={(event) => setPages(event.target.value)}
              />
              <p className="text-sm text-muted-foreground">
                {pagesInvalid
                  ? `Enter 1 to ${MAX_PAGES_PER_STUDENT} pages.`
                  : "Scans split into submissions of this many pages on their own. Leave it empty to use the PDF's page count."}
              </p>
            </div>
            <fieldset className="grid gap-2" disabled={percent !== null}>
              <legend className="mb-1 text-sm font-medium">
                Checking each split
              </legend>
              {(
                [
                  [
                    'course',
                    `Use the course setting${checks ? ` (${checksText(checks.check_splits).toLowerCase()})` : ''}`,
                  ],
                  ['always', checksText('always')],
                  ['skip_when_clean', checksText('skip_when_clean')],
                ] as const
              ).map(([value, label]) => (
                <label key={value} className="flex items-center gap-2 text-sm">
                  <input
                    type="radio"
                    name={`${id}-checks`}
                    value={value}
                    checked={splitChecks === value}
                    onChange={() => setSplitChecks(value)}
                  />
                  {label}
                </label>
              ))}
              <p className="text-sm text-muted-foreground">
                A split the check flags always stops for you to review.
              </p>
            </fieldset>
          </>
        )}
        {error && <ErrorAlert error={error} />}
        <div className="flex flex-wrap items-center gap-3">
          <Button
            type="submit"
            disabled={
              !file || !title.trim() || percent !== null || pagesInvalid
            }
          >
            {percent !== null && (
              <LoaderCircle
                className="motion-safe:animate-spin"
                aria-hidden="true"
              />
            )}
            {percent === null
              ? 'Create assignment'
              : percent < 100
                ? `Uploading ${percent}%`
                : 'Creating…'}
          </Button>
          <Button variant="ghost" render={<Link to="/assignments" />}>
            Cancel
          </Button>
        </div>
      </form>
      {!embedded && (
        <div className="mt-10 grid max-w-2xl gap-2 border-t pt-6">
          <h2 className="font-medium">No PDF yet?</h2>
          <p className="text-muted-foreground">
            Write the questions, answers, and rubric in GraderCraft. It makes a
            printable PDF with every box already drawn.
          </p>
          <Button
            variant="outline"
            data-tone="green"
            className="justify-self-start"
            render={<Link to="/assignments/new" search={{ write: true }} />}
          >
            <PencilLine aria-hidden="true" />
            Write questions instead
          </Button>
        </div>
      )}
    </div>
  );
}
