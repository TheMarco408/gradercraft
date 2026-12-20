import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Link } from '@tanstack/react-router';
import { RotateCcw } from 'lucide-react';
import { regradeRequestsQuery } from '@/api/regrade-requests';
import { when } from '@/lib/when';
import { ErrorAlert } from './error-alert';
import { Button } from './ui/button';
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from './ui/sheet';

const statusText = { open: 'Open', resolved: 'Resolved', denied: 'Denied' };

function List({
  assignmentId,
  names,
}: {
  assignmentId: string;
  names: (submissionId: number) => string;
}) {
  const { data, error, isPending } = useQuery(
    regradeRequestsQuery(assignmentId)
  );
  if (error) {
    return (
      <ErrorAlert
        className="mx-4"
        title="The requests could not be loaded."
        error={error}
      />
    );
  }
  if (isPending) return <p className="px-4 text-muted-foreground">Loading…</p>;
  if (data.length === 0) {
    return <p className="px-4 text-muted-foreground">No requests yet.</p>;
  }
  return (
    <ul className="grid gap-3 overflow-y-auto px-4 pb-4">
      {data.map((item) => (
        <li key={item.id} className="border p-2.5">
          <p className="flex flex-wrap items-baseline gap-x-2">
            <Link
              to="/assignments/$assignmentId/grade"
              params={{ assignmentId }}
              search={{
                submission: item.submission_id,
                question: item.question_id,
              }}
              className="font-medium underline-offset-4 hover:underline"
            >
              {names(item.submission_id)}
            </Link>
            <span
              className={
                item.status === 'open'
                  ? 'text-chart-4'
                  : 'text-muted-foreground'
              }
            >
              {statusText[item.status]}
            </span>
          </p>
          <p className="mt-1 whitespace-pre-wrap">{item.reason}</p>
          <p className="text-xs text-muted-foreground">
            Recorded {item.recorded_by ? `by ${item.recorded_by} ` : ''}on{' '}
            {when(item.recorded_at)}
          </p>
          {item.status !== 'open' && (
            <p className="mt-1 text-xs text-muted-foreground">
              {statusText[item.status]}{' '}
              {item.closed_by ? `by ${item.closed_by} ` : ''}
              {item.closed_at ? `on ${when(item.closed_at)}` : ''}
              {item.reply ? ` · Reply: ${item.reply}` : ''}
            </p>
          )}
        </li>
      ))}
    </ul>
  );
}

/** Review grades: how many requests are open, and a sheet listing them all. */
export function RegradeList({
  assignmentId,
  openCount,
  names,
}: {
  assignmentId: string;
  openCount: number;
  names: (submissionId: number) => string;
}) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button variant="attention" onClick={() => setOpen(true)}>
        <RotateCcw aria-hidden="true" />
        {openCount > 0
          ? `Regrade requests (${openCount} open)`
          : 'Regrade requests'}
      </Button>
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetContent className="gap-3 text-sm data-[side=right]:w-full data-[side=right]:sm:max-w-xl">
          <SheetHeader>
            <SheetTitle className="text-base">Regrade requests</SheetTitle>
            <SheetDescription className="text-sm">
              Open ones first, then the newest.
            </SheetDescription>
          </SheetHeader>
          {open && <List assignmentId={assignmentId} names={names} />}
        </SheetContent>
      </Sheet>
    </>
  );
}
