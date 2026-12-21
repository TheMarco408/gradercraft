import { useId, useState } from 'react';
import { Link, useRouter } from '@tanstack/react-router';
import { useQuery } from '@tanstack/react-query';
import { FileText, FileUp, LoaderCircle, PencilLine } from 'lucide-react';
import { serverInfoQuery } from '@/api/server';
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
  if (!canCreate)
    return (
      <PageHeading
        title="Create assignment"
        description={CREATE_INSTRUCTORS_ONLY}
      />
    );
  return write ? <AssignmentEditor /> : <StartPage />;
}

/** Three ways to start: a folder (the person at the server's computer
 * only), a blank PDF, or writing the questions. */
function StartPage() {
  const info = useQuery(serverInfoQuery);
  const folders = info.data?.can_open_folders === true;
  const [upload, setUpload] = useState(false);
  if (!folders) return <TemplateForm />;
  return (
    <div className="custom-scrollbar min-h-0 flex-1 overflow-y-auto pb-8">
      <PageHeading
        title="Create assignment"
        description="Start from a folder of this assignment's files, a blank PDF, or questions you write here."
      />
      <FolderIntake />
      <div className="mt-10 grid max-w-2xl gap-3 border-t pt-6">
        <h2 className="font-medium">Or start another way</h2>
        <div className="flex flex-wrap gap-3">
          <Button
            variant="outline"
            aria-expanded={upload}
            onClick={() => setUpload((open) => !open)}
          >
            <FileUp aria-hidden="true" />
            Upload a PDF
          </Button>
          <Button
            variant="outline"
            render={<Link to="/assignments/new" search={{ write: true }} />}
          >
            <PencilLine aria-hidden="true" />
            Write questions
          </Button>
        </div>
      </div>
      {upload && (
        <div className="mt-6">
          <TemplateForm embedded />
        </div>
      )}
    </div>
  );
}

function TemplateForm({ embedded = false }: { embedded?: boolean }) {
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
          ? 'grid gap-4'
          : 'custom-scrollbar min-h-0 flex-1 overflow-y-auto pb-8'
      }
    >
      {embedded ? (
        <p className="max-w-2xl text-sm text-muted-foreground">{description}</p>
      ) : (
        <PageHeading title="Create assignment" description={description} />
      )}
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
