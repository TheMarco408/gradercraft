import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { RotateCcw } from 'lucide-react';
import {
  closeRegradeRequest,
  recordRegradeRequest,
  regradeInvalidations,
  regradeRequestsQuery,
  type RegradeRequest as Request,
} from '@/api/regrade-requests';
import { when } from '@/lib/when';
import { ErrorAlert } from './error-alert';
import { Button } from './ui/button';
import { Label } from './ui/label';
import { Textarea } from './ui/textarea';

type Form = 'record' | 'resolve' | 'deny' | null;

function useRefresh(assignmentId: string) {
  const client = useQueryClient();
  return () =>
    Promise.all(
      regradeInvalidations(assignmentId).map((queryKey) =>
        client.invalidateQueries({ queryKey })
      )
    );
}

/** A reason or reply, asked for in place: a short form with Save and Cancel. */
function ReplyForm({
  label,
  required,
  action,
  pending,
  error,
  errorTitle,
  onSubmit,
  onCancel,
}: {
  label: string;
  required: boolean;
  action: string;
  pending: boolean;
  error: unknown;
  errorTitle: string;
  onSubmit: (text: string) => void;
  onCancel: () => void;
}) {
  const [text, setText] = useState('');
  return (
    <form
      className="mt-2 grid gap-2"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit(text);
      }}
    >
      <Label htmlFor="regrade-text">{label}</Label>
      <Textarea
        id="regrade-text"
        value={text}
        maxLength={4000}
        rows={3}
        autoFocus
        onChange={(event) => setText(event.target.value)}
      />
      {error != null && <ErrorAlert title={errorTitle} error={error} />}
      <div className="flex gap-2">
        <Button
          type="submit"
          size="sm"
          disabled={pending || (required && !text.trim())}
        >
          {action}
        </Button>
        <Button type="button" size="sm" variant="outline" onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

/** Regrade requests on the current answer: the open one above the rubric, with
 * Resolve and Deny, or a button to record one. Staff record it for the student. */
export function RegradeRequestBar({
  assignmentId,
  submissionId,
  questionId,
}: {
  assignmentId: string;
  submissionId: number;
  questionId: string;
}) {
  const { data } = useQuery(regradeRequestsQuery(assignmentId));
  const refresh = useRefresh(assignmentId);
  const [form, setForm] = useState<Form>(null);
  const open: Request | undefined = data?.find(
    (item) =>
      item.status === 'open' &&
      item.submission_id === submissionId &&
      item.question_id === questionId
  );
  const record = useMutation({
    mutationFn: (reason: string) =>
      recordRegradeRequest(assignmentId, submissionId, questionId, reason),
    onSuccess: async () => {
      await refresh();
      // Only the record form closes: Resolve or Deny may already be open.
      setForm((current) => (current === 'record' ? null : current));
    },
  });
  const close = useMutation({
    mutationFn: ({
      decision,
      reply,
    }: {
      decision: 'resolve' | 'deny';
      reply: string;
    }) => closeRegradeRequest(assignmentId, open!.id, decision, reply),
    onSuccess: async () => {
      await refresh();
      setForm(null);
    },
    // Someone else may have closed it already: show their result.
    onError: () => void refresh(),
  });
  const cancel = () => {
    record.reset();
    close.reset();
    setForm(null);
  };

  if (!open) {
    return (
      <div className="mb-4 text-sm">
        {form === 'record' ? (
          <div className="border p-2.5">
            <ReplyForm
              label="Why does the student ask for a regrade?"
              required
              action="Record request"
              pending={record.isPending}
              error={record.error}
              errorTitle="The request could not be recorded."
              onSubmit={(text) => record.mutate(text)}
              onCancel={cancel}
            />
          </div>
        ) : (
          <Button
            variant="attention"
            size="sm"
            onClick={() => setForm('record')}
          >
            <RotateCcw aria-hidden="true" />
            Record regrade request
          </Button>
        )}
      </div>
    );
  }
  return (
    <section
      aria-label="Regrade request"
      className="mb-4 border border-chart-4/40 bg-chart-4/10 p-2.5 text-sm"
    >
      <p className="flex items-center gap-2 font-medium">
        <RotateCcw className="size-4 text-chart-4" aria-hidden="true" />
        Regrade requested
      </p>
      <p className="mt-1 whitespace-pre-wrap">{open.reason}</p>
      <p className="mt-1 text-xs text-muted-foreground">
        Recorded {open.recorded_by ? `by ${open.recorded_by} ` : ''}on{' '}
        {when(open.recorded_at)}
      </p>
      {form === 'resolve' || form === 'deny' ? (
        <ReplyForm
          key={form}
          label={
            form === 'deny'
              ? 'Reply to the student (required)'
              : 'Reply to the student (optional)'
          }
          required={form === 'deny'}
          action={form === 'deny' ? 'Deny request' : 'Resolve request'}
          pending={close.isPending}
          error={close.error}
          errorTitle="The request could not be closed."
          onSubmit={(reply) => close.mutate({ decision: form, reply })}
          onCancel={cancel}
        />
      ) : (
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <Button size="sm" onClick={() => setForm('resolve')}>
            Resolve
          </Button>
          <Button size="sm" variant="outline" onClick={() => setForm('deny')}>
            Deny
          </Button>
          <span className="text-xs text-muted-foreground">
            Save the new grade first, then resolve.
          </span>
        </div>
      )}
    </section>
  );
}
