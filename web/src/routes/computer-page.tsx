/**
 * The This computer page: whether everything GraderCraft uses works here, and
 * what to do when something does not, and whether there is a newer version. It
 * opens with or without a course, from
 * the icon beside the Appearance button.
 */
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { CircleAlert, CircleCheck, CircleX, RefreshCw } from 'lucide-react';
import { coursesFolderQuery } from '@/api/help';
import { healthQuery, type HealthCheck } from '@/api/setup';
import { CoursesFolderDetails } from '@/components/courses-folder';
import { ErrorAlert } from '@/components/error-alert';
import { PageHeading } from '@/components/page-heading';
import { UpdateSection } from '@/components/update-section';
import { Button } from '@/components/ui/button';

/** A check's result as an icon, with its meaning for screen readers. */
function StatusIcon({ status }: { status: HealthCheck['status'] }) {
  if (status === 'ready')
    return (
      <CircleCheck
        className="size-4 shrink-0 text-emerald-600"
        aria-label="Ready"
      />
    );
  if (status === 'broken')
    return (
      <CircleX
        className="size-4 shrink-0 text-destructive"
        aria-label="Broken"
      />
    );
  return (
    <CircleAlert
      className="size-4 shrink-0 text-amber-600"
      aria-label="Needs attention"
    />
  );
}

/** The page. Checks run when it opens, and again with the button. */
export default function ComputerPage() {
  const health = useQuery(healthQuery);
  const queryClient = useQueryClient();
  /** Run the checks again, and look in the courses folder again. */
  function checkAgain() {
    void health.refetch();
    void queryClient.invalidateQueries({
      queryKey: coursesFolderQuery.queryKey,
    });
  }
  return (
    <>
      <PageHeading
        title="This computer"
        description="Everything needed to grade comes with GraderCraft. Only a row that is not ready asks you to do something."
        actions={
          <Button
            variant="outline"
            disabled={health.isFetching}
            onClick={checkAgain}
          >
            <RefreshCw aria-hidden="true" />
            {health.isFetching ? 'Checking…' : 'Check again'}
          </Button>
        }
      />
      <div className="grid max-w-3xl gap-10">
        <div className="grid gap-3">
          {health.error && (
            <ErrorAlert
              title="The checks could not run."
              error={health.error}
            />
          )}
          {!health.data && !health.error && (
            <p className="text-sm text-muted-foreground">
              Checking this computer…
            </p>
          )}
          {health.data && (
            <ul className="grid gap-0 rounded-md border">
              {health.data.checks.map((check) => (
                <li
                  key={check.name}
                  className="grid gap-1 border-b p-3 text-sm last:border-b-0"
                >
                  <div className="flex items-center gap-2">
                    <StatusIcon status={check.status} />
                    <span className="font-medium">{check.name}</span>
                  </div>
                  <p className="wrap-anywhere text-muted-foreground">
                    {check.detail}
                  </p>
                  {check.name === 'Courses folder' && <CoursesFolderDetails />}
                  {check.status !== 'ready' && check.impact && (
                    <p className="wrap-anywhere">{check.impact}</p>
                  )}
                  {check.status !== 'ready' && check.fix && (
                    <pre className="overflow-x-auto rounded bg-muted p-2 text-xs whitespace-pre-wrap">
                      {check.fix}
                    </pre>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>
        <UpdateSection />
      </div>
    </>
  );
}
