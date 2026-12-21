import { useMemo, useState, type KeyboardEvent, type ReactNode } from 'react';
import { Link } from '@tanstack/react-router';
import { DuplicateAssignmentButton } from '@/components/duplicate-assignment-dialog';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Plus, TriangleAlert, X } from 'lucide-react';
import {
  answerFieldsQuery,
  assignmentQAQuery,
  keyCheckQuery,
  saveRubric,
  type RubricItem,
} from '@/api/queries';
import {
  KeyChanged,
  refreshKey,
  saveKeyChange,
  type KeyChange,
} from '@/api/answer-key-save';
import { ApiError } from '@/api/client';
import {
  cleanAnswers,
  itemCredit,
  keyRows,
  sameList,
  type KeyRow,
} from '@/lib/answer-key-rows';
import { errorMessage } from '@/lib/error-message';
import { isWholeOrHalf, POINT_STEP } from '@/lib/points';
import { AddStandardRubricsButton } from './add-standard-rubrics';
import { ImportAnswersButton } from './import-answers-dialog';
import { PageHeading } from './page-heading';
import { PaneLoading } from './loading';
import { ErrorAlert } from './error-alert';
import { RubricEditor } from './rubric-editor';
import {
  KEY_INSTRUCTORS_ONLY,
  useCanChangeKey,
} from '@/hooks/use-can-change-key';
import { Button } from './ui/button';
import { Input } from './ui/input';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from './ui/table';

const reread = { staleTime: 0, refetchOnMount: 'always' } as const;

/** A value changed somewhere else: the table shows the newer key. */
const isNewerKey = (error: unknown) =>
  error instanceof KeyChanged ||
  (error instanceof ApiError && error.status === 409);

/**
 * The editable part of one cell. Tab moves between cells, Enter saves this
 * one and Esc puts back what was saved. (A comment box takes Enter as a new
 * line: Ctrl+Enter saves there.)
 */
function Cell({
  label,
  dirty,
  saving,
  error,
  valid = true,
  onSave,
  onCancel,
  children,
}: {
  label: string;
  dirty: boolean;
  saving: boolean;
  error?: string;
  valid?: boolean;
  onSave: () => void;
  onCancel: () => void;
  children: ReactNode;
}) {
  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    const target = event.target as HTMLElement;
    if (event.key === 'Escape') {
      if (!dirty) return;
      event.preventDefault();
      event.stopPropagation();
      onCancel();
    } else if (event.key === 'Enter' && !event.nativeEvent.isComposing) {
      if (target.tagName === 'BUTTON') return;
      if (target.tagName === 'TEXTAREA' && !(event.ctrlKey || event.metaKey))
        return;
      event.preventDefault();
      if (dirty && valid && !saving) onSave();
    }
  }
  return (
    <div
      role="group"
      aria-label={label}
      className="grid gap-1.5"
      onKeyDown={onKeyDown}
    >
      {children}
      {dirty && (
        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            size="xs"
            disabled={!valid || saving}
            onClick={onSave}
          >
            {saving ? 'Saving…' : 'Save'}
          </Button>
          <Button
            type="button"
            size="xs"
            variant="ghost"
            disabled={saving}
            onClick={onCancel}
          >
            Cancel
          </Button>
          <span className="text-muted-foreground">
            Enter saves, Esc cancels
          </span>
        </div>
      )}
      {error && (
        <p role="alert" className="text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}

type CellProps = {
  row: KeyRow;
  locked: boolean;
  saving: boolean;
  error?: string;
};

function PointsCell({
  row,
  locked,
  saving,
  error,
  onSave,
}: CellProps & { onSave: (change: KeyChange) => void }) {
  const [draft, setDraft] = useState(String(row.points));
  const points = Number(draft);
  const valid = draft.trim() !== '' && isWholeOrHalf(points);
  if (locked) return <span className="tabular-nums">{row.points}</span>;
  return (
    <Cell
      label={`Points for question ${row.number}`}
      dirty={draft !== String(row.points)}
      valid={valid}
      saving={saving}
      error={error}
      onSave={() => onSave({ kind: 'points', was: row.points, now: points })}
      onCancel={() => setDraft(String(row.points))}
    >
      <Input
        type="number"
        min="0"
        step={POINT_STEP}
        className="w-20 text-end tabular-nums"
        aria-label={`Points, question ${row.number}`}
        aria-invalid={!valid}
        value={draft}
        disabled={saving}
        onChange={(event) => setDraft(event.target.value)}
      />
    </Cell>
  );
}

function AnswersCell({
  row,
  locked,
  saving,
  error,
  onSave,
}: CellProps & { onSave: (change: KeyChange) => void }) {
  const multipleChoice = row.choices.length > 0;
  const [draft, setDraft] = useState<string[]>(
    row.answers.length || multipleChoice ? row.answers : ['']
  );
  const saved = row.answers;
  const now = cleanAnswers(draft, multipleChoice);
  if (locked)
    return (
      <span className="wrap-anywhere">
        {saved.length ? saved.join(' · ') : <em>No answer yet</em>}
      </span>
    );
  const reset = () => setDraft(saved.length || multipleChoice ? saved : ['']);
  return (
    <Cell
      label={`Correct answers for question ${row.number}`}
      dirty={!sameList(now, saved)}
      saving={saving}
      error={error}
      onSave={() => onSave({ kind: 'answers', was: saved, now })}
      onCancel={reset}
    >
      {multipleChoice ? (
        <fieldset className="grid gap-1" disabled={saving}>
          <legend className="sr-only">
            Correct choices for question {row.number}
          </legend>
          {row.choices.map((choice) => (
            <label key={choice.label} className="flex items-start gap-2">
              <input
                type="checkbox"
                className="mt-0.5 accent-primary"
                checked={draft.includes(choice.label)}
                onChange={(event) =>
                  setDraft(
                    event.target.checked
                      ? [...draft, choice.label]
                      : draft.filter((letter) => letter !== choice.label)
                  )
                }
              />
              <span className="wrap-anywhere">
                <b>{choice.label}</b> {choice.text}
              </span>
            </label>
          ))}
        </fieldset>
      ) : (
        <div className="grid gap-1.5">
          {draft.map((answer, index) => (
            <div key={index} className="flex items-center gap-1">
              <Input
                aria-label={`Correct answer ${index + 1}, question ${row.number}`}
                value={answer}
                disabled={saving}
                onChange={(event) =>
                  setDraft(
                    draft.map((value, at) =>
                      at === index ? event.target.value : value
                    )
                  )
                }
              />
              {draft.length > 1 && (
                <Button
                  type="button"
                  size="icon-xs"
                  variant="ghost"
                  disabled={saving}
                  aria-label={`Remove answer ${index + 1}, question ${row.number}`}
                  onClick={() =>
                    setDraft(draft.filter((_, at) => at !== index))
                  }
                >
                  <X aria-hidden="true" />
                </Button>
              )}
            </div>
          ))}
          <Button
            type="button"
            size="xs"
            variant="ghost"
            className="justify-self-start"
            disabled={saving}
            onClick={() => setDraft([...draft, ''])}
          >
            <Plus aria-hidden="true" />
            Add another answer
          </Button>
        </div>
      )}
    </Cell>
  );
}

const signed = (value: number | null | undefined) =>
  `${(value ?? 0) > 0 ? '+' : ''}${value ?? 0}`;

function RubricSummary({ row }: { row: KeyRow }) {
  if (!row.rubric.length)
    return (
      <p className="text-muted-foreground">
        No rubric: graded Correct or Incorrect.
      </p>
    );
  return (
    <ul className="grid gap-1">
      {row.rubric.map((item, index) => {
        const credit = itemCredit(row.rubric, row.points, item);
        const parts = item.subitems ?? [];
        return (
          <li
            key={index}
            data-credit={credit}
            className="answers-rubric-item border-s-2 ps-2"
          >
            <span className="font-medium">{item.label}</span>{' '}
            <span className="tabular-nums">
              {parts.length
                ? signed(
                    parts.reduce(
                      (sum, part) => sum + (part.points_delta ?? 0),
                      0
                    )
                  )
                : signed(item.points_delta)}
            </span>
            {item.default_comment && (
              <span className="text-muted-foreground">
                {' '}
                · {item.default_comment}
              </span>
            )}
            {!!parts.length && (
              <ul className="ms-3 list-disc ps-3 text-muted-foreground">
                {parts.map((part, at) => (
                  <li key={at}>
                    {part.label} {signed(part.points_delta)}
                    {part.default_comment ? ` · ${part.default_comment}` : ''}
                  </li>
                ))}
              </ul>
            )}
          </li>
        );
      })}
    </ul>
  );
}

function RubricCell({
  row,
  readOnly,
  saving,
  error,
  note,
  onSave,
}: Omit<CellProps, 'locked'> & {
  /** A grader sees the rubric but cannot change it. */
  readOnly: boolean;
  note?: string;
  onSave: (rubric: RubricItem[]) => void;
}) {
  const [draft, setDraft] = useState<RubricItem[] | null>(null);
  if (draft === null)
    return (
      <div className="grid gap-2">
        <RubricSummary row={row} />
        {!readOnly && (
          <Button
            type="button"
            size="xs"
            variant="outline"
            data-tone="blue"
            className="justify-self-start"
            aria-label={`Edit rubric, question ${row.number}`}
            onClick={() => setDraft(row.rubric)}
          >
            Edit rubric
          </Button>
        )}
        {note && (
          <p role="status" className="text-muted-foreground">
            {note}
          </p>
        )}
      </div>
    );
  return (
    <Cell
      label={`Rubric for question ${row.number}`}
      dirty
      saving={saving}
      error={error}
      onSave={() => onSave(draft)}
      onCancel={() => setDraft(null)}
    >
      <RubricEditor
        rubric={draft}
        points={row.points}
        disabled={saving}
        onChange={setDraft}
      />
    </Cell>
  );
}

function Problems({ messages }: { messages: string[] }) {
  if (!messages.length) return null;
  return (
    <ul className="mt-1 grid gap-0.5 text-destructive">
      {messages.map((message) => (
        <li key={message} className="flex items-start gap-1">
          <TriangleAlert
            className="mt-0.5 size-3.5 shrink-0"
            aria-hidden="true"
          />
          <span>This question {message}.</span>
        </li>
      ))}
    </ul>
  );
}

/** Points, correct answers and rubric of every question and part, editable in place. */
export function AnswersRubricTable({
  assignmentId,
  editUnavailableReason,
}: {
  assignmentId: string;
  /** Why points and answers cannot be changed; rubrics always can. */
  editUnavailableReason?: string;
}) {
  const client = useQueryClient();
  // Graders read the key; only instructors change it.
  const canChange = useCanChangeKey();
  const qa = useQuery({ ...assignmentQAQuery(assignmentId), ...reread });
  const fields = useQuery({ ...answerFieldsQuery(assignmentId), ...reread });
  const check = useQuery({ ...keyCheckQuery(assignmentId), ...reread });
  const rows = useMemo(
    () =>
      qa.data && fields.data
        ? keyRows(qa.data, fields.data, check.data?.problems ?? [])
        : [],
    [qa.data, fields.data, check.data]
  );
  const [saving, setSaving] = useState<string | null>(null);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [notes, setNotes] = useState<Record<string, string>>({});
  const [newer, setNewer] = useState('');

  async function run(cell: string, task: () => Promise<void>) {
    setSaving(cell);
    setErrors(({ [cell]: _gone, ...rest }) => rest);
    setNewer('');
    try {
      await task();
    } catch (cause) {
      if (isNewerKey(cause)) {
        await refreshKey(client, assignmentId);
        setNewer(
          `${errorMessage(cause)} The answer key shown now is the newer one; nothing was overwritten.`
        );
      } else {
        setErrors((current) => ({
          ...current,
          [cell]: errorMessage(cause, 'Could not save.'),
        }));
      }
    } finally {
      setSaving(null);
    }
  }

  const saveChange = (row: KeyRow, change: KeyChange) =>
    run(`${row.key}:${change.kind}`, () =>
      saveKeyChange(
        client,
        assignmentId,
        { questionId: row.questionId, version: row.version },
        change
      )
    );

  const saveRowRubric = (row: KeyRow, rubric: RubricItem[]) =>
    run(`${row.key}:rubric`, async () => {
      const result = await saveRubric(assignmentId, row.questionId, {
        version: row.version,
        rubric,
        expected_rubric: row.rubric,
      });
      await refreshKey(client, assignmentId);
      setNotes((current) => ({
        ...current,
        [row.key]: result.problems.length
          ? 'Saved. Some grades that use it could not be written into their files yet; they are written the next time this page syncs with the folder.'
          : 'Saved.',
      }));
    });

  const failure = qa.error ?? fields.error;
  const total = rows.reduce((sum, row) => sum + row.points, 0);
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PageHeading
        title="Answers & rubric"
        description="What is right and how many points it earns, for every question. Edit a cell in place; the full question editor is one button away."
        actions={
          // Spaced like every other page's actions; wraps on narrow windows.
          <div className="flex flex-wrap items-center justify-end gap-2">
            {canChange && (
              <AddStandardRubricsButton
                assignmentId={assignmentId}
                rows={rows}
              />
            )}
            {canChange && !editUnavailableReason && (
              <ImportAnswersButton assignmentId={assignmentId} />
            )}
            <DuplicateAssignmentButton assignmentId={assignmentId} />
            {canChange && (
              <Button
                variant="outline"
                data-tone="blue"
                nativeButton={false}
                render={
                  <Link
                    to="/assignments/$assignmentId"
                    params={{ assignmentId }}
                    search={{ view: 'editor' }}
                  />
                }
              >
                Edit questions &amp; layout
              </Button>
            )}
          </div>
        }
      />
      {/* The route's shell does not scroll (the question editor scrolls its own
          panes), so the table scrolls here, under its heading. */}
      <div
        className="min-h-0 flex-1 overflow-y-auto pb-8"
        data-testid="answers-rubric-scroll"
      >
        {!canChange && (
          <p role="status" className="mb-4 text-muted-foreground">
            {KEY_INSTRUCTORS_ONLY}
          </p>
        )}
        {canChange && editUnavailableReason && (
          <p role="status" className="mb-4 text-muted-foreground">
            {editUnavailableReason} Points and correct answers are locked; you
            can still edit rubrics.
          </p>
        )}
        {newer && (
          <p
            role="alert"
            className="mb-4 border border-destructive/40 p-3 text-destructive"
          >
            {newer}
          </p>
        )}
        {check.data?.errors.map((message) => (
          <p key={message} role="alert" className="mb-4 text-destructive">
            {message}
          </p>
        ))}
        {failure && !rows.length ? (
          <ErrorAlert error={failure} title="Could not load the answer key" />
        ) : !rows.length ? (
          <PaneLoading label="Loading the answer key…" />
        ) : (
          <Table className="min-w-[56rem] text-sm">
            <TableHeader>
              <TableRow>
                <TableHead scope="col">Question</TableHead>
                <TableHead scope="col">Points</TableHead>
                <TableHead scope="col">Correct answer(s)</TableHead>
                <TableHead scope="col">Rubric</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((row) => (
                <TableRow
                  key={row.key}
                  data-question={row.questionId}
                  className="align-top"
                >
                  <TableCell className="max-w-64 align-top whitespace-normal">
                    <div className="font-medium">
                      {row.number}
                      {row.title && (
                        <span className="font-normal wrap-anywhere">
                          {' '}
                          · {row.title}
                        </span>
                      )}
                    </div>
                    <Problems messages={row.problems} />
                  </TableCell>
                  <TableCell className="align-top">
                    <PointsCell
                      // Starts over from the saved value when the key changes.
                      key={row.points}
                      row={row}
                      locked={!canChange || !!editUnavailableReason}
                      saving={saving === `${row.key}:points`}
                      error={errors[`${row.key}:points`]}
                      onSave={(change) => void saveChange(row, change)}
                    />
                  </TableCell>
                  <TableCell className="min-w-56 align-top whitespace-normal">
                    <AnswersCell
                      key={JSON.stringify(row.answers)}
                      row={row}
                      locked={!canChange || !!editUnavailableReason}
                      saving={saving === `${row.key}:answers`}
                      error={errors[`${row.key}:answers`]}
                      onSave={(change) => void saveChange(row, change)}
                    />
                  </TableCell>
                  <TableCell className="min-w-72 align-top whitespace-normal">
                    <RubricCell
                      key={JSON.stringify(row.rubric)}
                      row={row}
                      readOnly={!canChange}
                      saving={saving === `${row.key}:rubric`}
                      error={errors[`${row.key}:rubric`]}
                      note={notes[row.key]}
                      onSave={(rubric) => void saveRowRubric(row, rubric)}
                    />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
        {!!rows.length && (
          <p className="mt-3 text-muted-foreground">
            {rows.length} {rows.length === 1 ? 'question' : 'questions'},{' '}
            {total} points in all.
          </p>
        )}
      </div>
    </div>
  );
}
