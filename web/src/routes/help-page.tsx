import { useState } from 'react';
import { Link } from '@tanstack/react-router';
import { useMutation, useQuery } from '@tanstack/react-query';
import { ArrowRight, Copy, FolderOpen, Search } from 'lucide-react';
import { workspaceBase } from '@/api/client';
import { authQuery } from '@/api/auth';
import {
  computerQuery,
  courseStorageQuery,
  showCourseFolder,
  type ComputerDetails,
  type CourseStorageDetails,
} from '@/api/help';
import { assignmentsQuery } from '@/api/queries';
import { serverInfoQuery } from '@/api/server';
import { coursesQuery, workspaceQuery } from '@/api/workspace';
import { ErrorAlert } from '@/components/error-alert';
import { GithubLink } from '@/components/github-link';
import { PageHeading } from '@/components/page-heading';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Kbd } from '@/components/ui/kbd';
import { Label } from '@/components/ui/label';
import { bugReportDetails, formatBytes, formatMemory } from '@/lib/help-format';
import {
  gradingActions,
  gradingKey,
  gradingShortcutRows,
  shortcutLabel,
} from '@/lib/grading-shortcuts';
import {
  helpTopics,
  searchTopics,
  type AssignmentPage,
  type HelpDestination,
} from '@/lib/help-topics';
import { howItWorksSteps } from '@/lib/how-it-works-steps';
import { usePreferences } from '@/stores/preferences';

const selectClass =
  'h-8 w-full min-w-0 rounded-md border border-input bg-transparent px-2 text-sm disabled:opacity-50';

const stepPages: AssignmentPage[] = [
  '/assignments/$assignmentId/outline',
  '/assignments/$assignmentId/scans',
  '/assignments/$assignmentId/grade',
  '/assignments/$assignmentId/review',
];

function GoThere({
  destination,
  assignmentId,
}: {
  destination: HelpDestination;
  assignmentId: string | undefined;
}) {
  const label = (
    <>
      Go there <ArrowRight aria-hidden="true" />
    </>
  );
  if ('nowhere' in destination) return null;
  if ('computer' in destination)
    return (
      <Button variant="outline" size="sm" render={<Link to="/computer" />}>
        {label}
      </Button>
    );
  if ('courses' in destination)
    return workspaceBase ? (
      <Button variant="outline" size="sm" render={<a href="/courses" />}>
        {label}
      </Button>
    ) : (
      <Button variant="outline" size="sm" render={<Link to="/courses" />}>
        {label}
      </Button>
    );
  if (!workspaceBase)
    return (
      <Button variant="outline" size="sm" render={<Link to="/courses" />}>
        Open a course first
      </Button>
    );
  if ('course' in destination)
    return (
      <Button
        variant="outline"
        size="sm"
        render={<Link to={destination.course} />}
      >
        {label}
      </Button>
    );
  if (!assignmentId)
    return (
      <Button variant="outline" size="sm" render={<Link to="/assignments" />}>
        Create an assignment first
      </Button>
    );
  return (
    <Button
      variant="outline"
      size="sm"
      render={<Link to={destination.assignment} params={{ assignmentId }} />}
    >
      {label}
    </Button>
  );
}

function FindFeature({
  instructor,
  assignmentId,
}: {
  instructor: boolean;
  assignmentId: string | undefined;
}) {
  const [query, setQuery] = useState('');
  const topics = searchTopics(
    helpTopics.filter((topic) => instructor || !topic.instructor),
    query
  );
  return (
    <section className="grid gap-3" aria-labelledby="help-find">
      <h2 id="help-find" className="text-base font-semibold">
        Find a feature
      </h2>
      <div className="relative max-w-md">
        <Search
          aria-hidden="true"
          className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
        />
        <Input
          type="search"
          aria-label="Search features"
          placeholder="What do you want to do? For example: Canvas, roster, header"
          className="pl-8"
          value={query}
          autoFocus
          onChange={(event) => setQuery(event.target.value)}
        />
      </div>
      <p role="status" className="sr-only">
        {topics.length} {topics.length === 1 ? 'feature' : 'features'} found.
      </p>
      {topics.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          Nothing matches “{query}”. Try another word.
        </p>
      ) : (
        <ul className="grid gap-2">
          {topics.map((topic) => (
            <li
              key={topic.id}
              className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border p-3"
            >
              <div className="min-w-0 flex-1 basis-64">
                <p className="text-sm font-medium">{topic.title}</p>
                <p className="text-sm text-muted-foreground">
                  {topic.description}
                </p>
                <p className="mt-1 text-xs text-muted-foreground">
                  {topic.where}
                </p>
              </div>
              <GoThere
                destination={topic.destination}
                assignmentId={assignmentId}
              />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function Steps({ assignmentId }: { assignmentId: string | undefined }) {
  return (
    <section className="grid gap-3" aria-labelledby="help-steps">
      <h2 id="help-steps" className="text-base font-semibold">
        The steps
      </h2>
      <ol className="grid gap-2 sm:grid-cols-2">
        {howItWorksSteps.map((step, index) => (
          <li
            key={step.title}
            className="flex flex-col gap-2 rounded-md border p-3"
          >
            <p className="text-sm font-medium">
              {index + 1}. {step.title}
            </p>
            <p className="flex-1 text-sm text-muted-foreground">
              {step.description}
            </p>
            <div>
              <GoThere
                destination={{ assignment: stepPages[index] }}
                assignmentId={assignmentId}
              />
            </div>
          </li>
        ))}
      </ol>
    </section>
  );
}

function Shortcuts() {
  const enabled = usePreferences((state) => state.gradingShortcuts);
  const bindings = usePreferences((state) => state.gradingBindings);
  const key = (label: string) => <Kbd>{label}</Kbd>;
  return (
    <section className="grid gap-3" aria-labelledby="help-keys">
      <h2 id="help-keys" className="text-base font-semibold">
        Keyboard shortcuts
      </h2>
      <dl className="grid max-w-xl grid-cols-[1fr_auto] gap-x-6 gap-y-1.5 text-sm">
        <dt className="text-muted-foreground">Open Help (outside grading)</dt>
        <dd>{key('?')}</dd>
        <dt className="text-muted-foreground">Show or hide the sidebar</dt>
        <dd>{key(shortcutLabel('Mod+B'))}</dd>
      </dl>
      <h3 className="mt-2 text-sm font-medium">While grading</h3>
      {!enabled && (
        <p className="text-sm text-muted-foreground">
          Grading shortcuts are turned off. Turn them on from the keyboard
          button on the Grade page.
        </p>
      )}
      <dl className="grid max-w-xl grid-cols-[1fr_auto] gap-x-6 gap-y-1.5 text-sm">
        {gradingShortcutRows.map(({ label, actions }) => (
          <div key={label} className="contents">
            <dt className="text-muted-foreground">{label}</dt>
            <dd className="flex gap-1">
              {actions.map((action) => {
                const value = gradingKey(action, bindings);
                return value === null ? (
                  <span key={action} className="text-muted-foreground">
                    Not set
                  </span>
                ) : (
                  <Kbd key={action} title={gradingActions[action].label}>
                    {shortcutLabel(value)}
                  </Kbd>
                );
              })}
            </dd>
          </div>
        ))}
        <dt className="text-muted-foreground">Rubric items 1 to 10</dt>
        <dd>{key('1 … 0')}</dd>
        <dt className="text-muted-foreground">
          Rubric item, save and next ungraded, then the next question (works
          while typing feedback)
        </dt>
        <dd>{key(`${shortcutLabel('Alt+1')} … ${shortcutLabel('Alt+0')}`)}</dd>
      </dl>
      <p className="text-sm text-muted-foreground">
        These are your keys on this browser. Change them on the Grade page:
        press {key('?')} there, then Customize.
      </p>
      <h3 className="mt-2 text-sm font-medium">
        Arranging scan pages (with a page focused on the Scans page)
      </h3>
      <dl className="grid max-w-xl grid-cols-[1fr_auto] gap-x-6 gap-y-1.5 text-sm">
        <dt className="text-muted-foreground">
          Go to the next page, or the next submission
        </dt>
        <dd>{key('← → ↑ ↓')}</dd>
        <dt className="text-muted-foreground">Select a range</dt>
        <dd>{key('Shift + arrows')}</dd>
        <dt className="text-muted-foreground">Select or unselect one page</dt>
        <dd>{key('Enter')}</dd>
        <dt className="text-muted-foreground">Select every page</dt>
        <dd>{key(shortcutLabel('Mod+A'))}</dd>
        <dt className="text-muted-foreground">Preview the page</dt>
        <dd>{key('Space')}</dd>
        <dt className="text-muted-foreground">Move the page one place</dt>
        <dd>{key(', .')}</dd>
        <dt className="text-muted-foreground">Move the selection to…</dt>
        <dd>{key('M')}</dd>
        <dt className="text-muted-foreground">
          Make the selection a new submission
        </dt>
        <dd>{key('N')}</dd>
        <dt className="text-muted-foreground">Rotate the selection</dt>
        <dd>{key('R')}</dd>
        <dt className="text-muted-foreground">Leave the selection out</dt>
        <dd>{key('Delete')}</dd>
        <dt className="text-muted-foreground">Clear the selection</dt>
        <dd>{key('Esc')}</dd>
      </dl>
    </section>
  );
}

function Fact({ term, value }: { term: string; value: React.ReactNode }) {
  return (
    <div className="contents">
      <dt className="text-muted-foreground">{term}</dt>
      <dd className="min-w-0 wrap-anywhere">{value}</dd>
    </div>
  );
}

function ThisComputer() {
  const computer = useQuery(computerQuery);
  const [copied, setCopied] = useState('');
  const data = computer.data;
  async function copy(details: ComputerDetails) {
    try {
      await navigator.clipboard.writeText(bugReportDetails(details));
      setCopied('Copied. The computer’s name is left out.');
    } catch {
      setCopied('Could not copy. Select the details and copy them instead.');
    }
  }
  return (
    <section className="grid gap-3" aria-labelledby="help-computer">
      <h2 id="help-computer" className="text-base font-semibold">
        This computer
      </h2>
      {computer.error && (
        <ErrorAlert
          title="This computer’s details could not load."
          error={computer.error}
        />
      )}
      {computer.isPending && (
        <p className="text-sm text-muted-foreground">Reading…</p>
      )}
      {data && (
        <>
          <dl className="grid max-w-xl grid-cols-[auto_1fr] gap-x-6 gap-y-1.5 text-sm">
            <Fact
              term="Computer name"
              value={data.computer_name ?? 'Unknown'}
            />
            <Fact term="GraderCraft" value={data.app_version} />
            <Fact
              term="System"
              value={`${data.os_name} ${data.os_version} (${data.architecture})`}
            />
            <Fact term="Processor" value={data.processor ?? 'Unknown'} />
            <Fact
              term="Cores"
              value={
                data.cores === null
                  ? 'Unknown'
                  : data.physical_cores && data.physical_cores !== data.cores
                    ? `${data.cores} (${data.physical_cores} physical)`
                    : String(data.cores)
              }
            />
            <Fact term="Memory" value={formatMemory(data.memory_bytes)} />
            <Fact
              term="Free space"
              value={`${formatBytes(data.disk_free_bytes)} of ${formatBytes(data.disk_total_bytes)} on the drive with ${data.courses_folder}`}
            />
            <Fact
              term="Tesseract"
              value={data.tesseract_version ?? 'Not installed (optional)'}
            />
          </dl>
          <div className="flex flex-wrap items-center gap-3">
            <Button variant="outline" size="sm" onClick={() => copy(data)}>
              <Copy aria-hidden="true" />
              Copy details for a bug report
            </Button>
            <p role="status" className="text-sm text-muted-foreground">
              {copied}
            </p>
          </div>
          <p className="text-sm text-muted-foreground">
            Nothing here leaves this computer unless you paste it somewhere. For
            whether everything GraderCraft uses is working, see{' '}
            <Link to="/computer" className="underline">
              This computer
            </Link>
            .
          </p>
        </>
      )}
    </section>
  );
}

function StorageFacts({ storage }: { storage: CourseStorageDetails }) {
  const show = useMutation({
    mutationFn: () => showCourseFolder(storage.id),
  });
  const kinds = [
    ['Scans', storage.scans_bytes],
    ['Student papers and pictures', storage.files_bytes],
    ['Feedback PDFs', storage.feedback_bytes],
    ['Grades database', storage.database_bytes],
    ['Other', storage.other_bytes],
  ] as const;
  return (
    <>
      <dl className="grid max-w-xl grid-cols-[auto_1fr] gap-x-6 gap-y-1.5 text-sm">
        <Fact term="Folder" value={<code>{storage.folder}</code>} />
        {storage.available && (
          <>
            <Fact
              term="Size"
              value={`${formatBytes(storage.total_bytes)} in ${storage.file_count} files`}
            />
            {kinds.map(([term, bytes]) => (
              <Fact key={term} term={`· ${term}`} value={formatBytes(bytes)} />
            ))}
            <Fact
              term="Holds"
              value={`${storage.assignments} ${storage.assignments === 1 ? 'assignment' : 'assignments'}, ${storage.submissions} ${storage.submissions === 1 ? 'submission' : 'submissions'}`}
            />
            <Fact
              term="Free on its drive"
              value={formatBytes(storage.disk_free_bytes)}
            />
          </>
        )}
      </dl>
      {!storage.available && (
        <p className="text-sm text-muted-foreground">
          This course’s folder can’t be found. If it was on a drive that is not
          connected, connect it; otherwise remove the course from the course
          list.
        </p>
      )}
      <div className="flex flex-wrap items-center gap-3">
        {storage.can_show_folder && storage.available && (
          <Button
            variant="outline"
            size="sm"
            disabled={show.isPending}
            onClick={() => show.mutate()}
          >
            <FolderOpen aria-hidden="true" />
            Show in Finder or Explorer
          </Button>
        )}
      </div>
      {show.error && (
        <ErrorAlert title="The folder could not be shown." error={show.error} />
      )}
      <p className="text-sm text-muted-foreground">
        To free space, save a course copy (Settings → Course copies), then
        delete the course; open the copy from the course list when you need it
        again.
      </p>
    </>
  );
}

function CourseStorage({ currentId }: { currentId: string | undefined }) {
  const courses = useQuery(coursesQuery);
  const [chosen, setChosen] = useState<string>();
  const id = chosen ?? currentId ?? courses.data?.[0]?.id;
  const storage = useQuery({
    ...courseStorageQuery(id ?? ''),
    enabled: Boolean(id),
  });
  return (
    <section className="grid gap-3" aria-labelledby="help-storage">
      <h2 id="help-storage" className="text-base font-semibold">
        Course storage
      </h2>
      {courses.error && (
        <ErrorAlert title="The courses could not load." error={courses.error} />
      )}
      {courses.data?.length === 0 && (
        <p className="text-sm text-muted-foreground">
          There are no courses yet.
        </p>
      )}
      {courses.data && courses.data.length > 0 && (
        <div className="grid max-w-xs gap-1.5">
          <Label htmlFor="help-course">Course</Label>
          <select
            id="help-course"
            className={selectClass}
            value={id}
            onChange={(event) => setChosen(event.target.value)}
          >
            {courses.data.map((course) => (
              <option key={course.id} value={course.id}>
                {course.name
                  ? `${course.number}: ${course.name}`
                  : course.number}
              </option>
            ))}
          </select>
        </div>
      )}
      {storage.error && (
        <ErrorAlert
          title="This course’s storage could not load."
          error={storage.error}
        />
      )}
      {storage.isFetching && !storage.data && (
        <p className="text-sm text-muted-foreground">Measuring…</p>
      )}
      {storage.data && <StorageFacts storage={storage.data} />}
    </section>
  );
}

/**
 * The licences of the software inside GraderCraft, which those licences ask
 * us to pass on. Saved as a file: the desktop window has no Back button to
 * return from a page of plain text.
 */
function Licences() {
  const { data } = useQuery(computerQuery);
  // Assets are kept by the browser for a year, so the address changes with
  // the version; otherwise an update would still show the old notices.
  const version = encodeURIComponent(data?.app_version ?? '');
  return (
    <section className="grid gap-3" aria-labelledby="help-licences">
      <h2 id="help-licences" className="text-base font-semibold">
        Licences
      </h2>
      <p className="text-sm text-muted-foreground">
        GraderCraft is free software under the MIT License, built with the work
        of many others.{' '}
        <a
          href={`/assets/THIRD_PARTY_LICENSES.txt?v=${version}`}
          download="GraderCraft licences.txt"
          className="underline"
        >
          Download their licence notices
        </a>
        .
      </p>
    </section>
  );
}

export default function HelpPage() {
  const auth = useQuery(authQuery);
  const server = useQuery(serverInfoQuery);
  const workspace = useQuery({
    ...workspaceQuery,
    enabled: Boolean(workspaceBase),
  });
  const assignments = useQuery({
    ...assignmentsQuery,
    enabled: Boolean(workspaceBase),
  });
  const [assignmentChoice, setAssignmentChoice] = useState<string>();
  const list = assignments.data ?? [];
  // The newest assignment unless another is chosen: most help is about the current one.
  const assignmentId = assignmentChoice ?? list.at(-1)?.id;
  const instructor =
    !auth.data?.enabled || auth.data.role === 'instructor' || auth.data.admin;
  const atComputer = Boolean(server.data?.can_quit);
  return (
    <>
      <PageHeading
        title="Help"
        description="Find a feature, see the keys, and check this computer and your courses."
        actions={<GithubLink />}
      />
      <div className="grid max-w-3xl gap-10">
        {list.length > 1 && (
          <div className="grid max-w-xs gap-1.5">
            <Label htmlFor="help-assignment">Links go to the assignment</Label>
            <select
              id="help-assignment"
              className={selectClass}
              value={assignmentId}
              onChange={(event) => setAssignmentChoice(event.target.value)}
            >
              {list.map((assignment) => (
                <option key={assignment.id} value={assignment.id}>
                  {assignment.title}
                </option>
              ))}
            </select>
          </div>
        )}
        <FindFeature instructor={instructor} assignmentId={assignmentId} />
        <Steps assignmentId={assignmentId} />
        <Shortcuts />
        {atComputer && <ThisComputer />}
        {(atComputer || (workspaceBase && instructor)) && (
          <CourseStorage currentId={workspace.data?.id} />
        )}
        {atComputer && <Licences />}
      </div>
    </>
  );
}
