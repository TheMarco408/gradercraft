/**
 * The grade being edited on the Grade page: what was saved, what is typed,
 * and the saving, confirming and moving on between them. The grading panel
 * draws it; this hook keeps saves in order and never loses typed work.
 */
import { errorMessage } from '@/lib/error-message';
import { useEffect, useRef, useState } from 'react';
import { useBlocker } from '@tanstack/react-router';
import { useQueryClient } from '@tanstack/react-query';
import { useGradingHotkeys } from '@/hooks/use-grading-hotkeys';
import { rubricActions, rubricNextActions } from '@/lib/grading-shortcuts';
import {
  answerQuery,
  confirmAiDraft,
  saveAnswer,
  submissionsQuery,
  type Answer,
  type GradeEdit,
  type Question,
} from '@/api/queries';
import { rubricScore, selectRubric } from '@/lib/grading';
import { parseAiDraft } from '@/lib/ai-draft';

import {
  GradeDrafts,
  acknowledgeDraft,
  draftFor,
  sameDraft,
  type Draft,
  type Recovery,
} from '@/lib/grade-drafts';
import { ApiError } from '@/api/client';

/** Serialize saves, retaining edits made during a request and flushing before navigation. */
export function useGradeEditor({
  assignmentId,
  question,
  answer,
  navigating,
  onNext,
  paused = false,
}: {
  assignmentId: string;
  question: Question;
  answer: Answer;
  navigating: boolean;
  /** Opens the next response to grade; undefined when nothing is left. */
  onNext: (() => void) | undefined;
  /** True while something else owns the keyboard, such as the rubric editor. */
  paused?: boolean;
}) {
  const client = useQueryClient();
  const [saved, setSaved] = useState(answer);
  const savedRef = useRef(answer);
  const [draft, setDraft] = useState(() => draftFor(answer));
  const draftRef = useRef(draft);
  const [journal] = useState(
    () =>
      new GradeDrafts(
        answer.workspace_id,
        assignmentId,
        answer.submission_id,
        question.id
      )
  );
  const [recovered, setRecovered] = useState(() => {
    const current = draftFor(answer);
    const records = journal.candidates();
    const empty = records.filter(
      ({ value }) =>
        sameDraft(value.draft, current) ||
        (value.pending === null && sameDraft(value.draft, value.base))
    );
    journal.discard(empty.map(({ key }) => key));
    return records.filter((record) => !empty.includes(record));
  });
  const offered = useRef(recovered.map(({ key }) => key));
  const pending = useRef<GradeEdit | null>(null);
  const [conflict, setConflict] = useState<Answer | null>(null);
  // Who the question is assigned to, while asking whether to grade it anyway.
  const [assignedTo, setAssignedTo] = useState<string | null>(null);
  const confirmedAssigned = useRef(false);
  // "Don't grade it" was chosen: the next edit asks again instead of
  // staying blocked behind the "Not saved" message.
  const declinedAssigned = useRef(false);
  const [saving, setSaving] = useState(false);
  const flight = useRef<Promise<boolean> | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const [reloading, setReloading] = useState(false);
  const [reloadOpen, setReloadOpen] = useState(false);
  const feedback = useRef<HTMLTextAreaElement>(null);
  const scoreInput = useRef<HTMLInputElement>(null);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  const errorRef = useRef('');
  const [leaving, setLeaving] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [confirmError, setConfirmError] = useState('');
  const dirty = !sameDraft(draft, draftFor(saved));
  const validScore =
    !draft.manual ||
    draft.score === '' ||
    (Number.isFinite(Number(draft.score)) && Number(draft.score) >= 0);
  const score = draft.manual
    ? draft.score === ''
      ? null
      : Number(draft.score)
    : rubricScore(question, draft.labels);
  const busy = navigating || reloading || leaving;

  function fail(text: string) {
    errorRef.current = text;
    setError(text);
  }
  function replaceDraft(value: Draft) {
    draftRef.current = value;
    setDraft(value);
  }
  function hasChanges() {
    return (
      pending.current !== null ||
      !sameDraft(draftRef.current, draftFor(savedRef.current))
    );
  }
  function cancelTimer() {
    clearTimeout(timer.current);
  }

  function storeDraft() {
    journal.save({
      base: draftFor(savedRef.current),
      revision: savedRef.current.revision,
      context: savedRef.current.context_revision,
      draft: draftRef.current,
      pending: pending.current,
    });
  }

  const receivedRevision = useRef(answer.revision);
  useEffect(() => {
    if (receivedRevision.current === answer.revision) return;
    receivedRevision.current = answer.revision;
    if (!flight.current && !hasChanges()) {
      savedRef.current = answer;
      setSaved(answer);
      replaceDraft(draftFor(answer));
    }
  }, [answer]);
  useEffect(() => () => clearTimeout(timer.current), []);

  function cache(result: Answer) {
    const key = answerQuery(
      assignmentId,
      answer.submission_id,
      question.id
    ).queryKey;
    const current = client.getQueryData(key);
    if (current && Number(current.revision) > Number(result.revision)) return;
    client.setQueryData(
      answerQuery(assignmentId, answer.submission_id, question.id).queryKey,
      result
    );
    client.setQueryData(submissionsQuery(assignmentId).queryKey, (items) =>
      items?.map((item) =>
        item.id === answer.submission_id
          ? {
              ...item,
              question_scores: {
                ...item.question_scores,
                [question.id]: result.points_awarded,
              },
            }
          : item
      )
    );
  }

  function flush(): Promise<boolean> {
    cancelTimer();
    if (flight.current) return flight.current;
    if (errorRef.current) return Promise.resolve(false);
    if (!hasChanges()) {
      journal.clear();
      return Promise.resolve(true);
    }
    setSaving(true);
    const request = (async () => {
      while (hasChanges()) {
        const value = draftRef.current;
        if (
          value.manual &&
          (scoreInput.current?.validity.badInput ||
            (value.score !== '' &&
              (!Number.isFinite(Number(value.score)) ||
                Number(value.score) < 0)))
        ) {
          fail('Enter a score of zero or more.');
          return false;
        }
        const previous = savedRef.current;
        const body: GradeEdit = pending.current ?? {
          request_id: crypto.randomUUID(),
          expected_context_revision: previous.context_revision,
          expected_revision: previous.revision,
          rubric_labels: value.manual ? [] : value.labels,
          analysis: value.analysis,
          score_mode: value.manual ? 'manual' : 'rubric',
          points_awarded:
            value.manual && value.score !== '' ? Number(value.score) : null,
          confirm_assigned: confirmedAssigned.current,
        };
        try {
          pending.current = body;
          storeDraft();
          const result = await saveAnswer(
            assignmentId,
            answer.submission_id,
            question.id,
            body
          );
          pending.current = null;
          savedRef.current = result.answer;
          setSaved(result.answer);
          replaceDraft(acknowledgeDraft(draftRef.current, body, result.answer));
          cache(result.answer);
          if (hasChanges()) storeDraft();
          else journal.clear();
          if (offered.current.length) {
            journal.discard(offered.current);
            offered.current = [];
            setRecovered([]);
          }
        } catch (cause) {
          if (cause instanceof ApiError && cause.status === 422)
            pending.current = null;
          if (
            cause instanceof ApiError &&
            cause.status === 409 &&
            cause.assignedTo
          ) {
            // Keep the request: confirming sends it again, flagged.
            setAssignedTo(cause.assignedTo);
            return false;
          }
          if (cause instanceof ApiError && cause.status === 409) {
            try {
              const current = await client.fetchQuery({
                ...answerQuery(assignmentId, answer.submission_id, question.id),
                staleTime: 0,
              });
              setConflict(current);
            } catch {
              /* Keep the durable request for a later retry. */
            }
          }
          fail(errorMessage(cause, 'Could not save. Try again.'));
          return false;
        }
      }
      setMessage('Saved');
      return true;
    })();
    flight.current = request;
    void request.finally(() => {
      flight.current = null;
      setSaving(false);
    });
    return request;
  }

  function confirmAssigned() {
    confirmedAssigned.current = true;
    if (pending.current)
      pending.current = { ...pending.current, confirm_assigned: true };
    setAssignedTo(null);
    void flush();
  }
  function declineAssigned() {
    const grader = assignedTo;
    pending.current = null;
    setAssignedTo(null);
    declinedAssigned.current = true;
    fail(`Not saved: this question is assigned to ${grader}.`);
  }

  function change(next: Draft) {
    replaceDraft(next);
    try {
      storeDraft();
    } catch (cause) {
      fail(errorMessage(cause, 'Could not preserve this draft.'));
      return;
    }
    setMessage('');
    cancelTimer();
    if (errorRef.current === 'Enter a score of zero or more.') fail('');
    if (declinedAssigned.current) {
      declinedAssigned.current = false;
      fail('');
    }
    if (!errorRef.current) {
      timer.current = setTimeout(() => void flush(), 500);
    }
  }
  function choose(index: number) {
    change({
      ...draftRef.current,
      manual: false,
      labels: selectRubric(question, draftRef.current.labels, index),
    });
  }
  /** Choose the item (never unchoose it), save, and go to the next response
   * that needs a grade, in this question or the next: what Alt+number does. */
  function chooseAndNext(index: number) {
    const option = question.rubric[index];
    if (!option) return;
    if (!draftRef.current.labels.includes(option.label)) choose(index);
    void persist(true);
  }
  function clearScore() {
    change({ ...draftRef.current, labels: [], manual: false, score: '' });
  }

  const blocker = useBlocker({
    withResolver: true,
    shouldBlockFn: async () => {
      if (!hasChanges() && !flight.current) return false;
      setLeaving(true);
      const ok = await flush();
      setLeaving(false);
      return !ok && hasChanges();
    },
    enableBeforeUnload: () => hasChanges() || flight.current !== null,
  });

  /** Confirm the saved AI grade as it stands, as the Confirm button does.
   * True when it was confirmed or there was no unreviewed AI grade to
   * confirm; false, with `confirmError` set, when the server refused. */
  async function confirmDraft() {
    const previous = savedRef.current;
    const draft = parseAiDraft(previous.analysis);
    if (draft === null || draft.reviewed) return true;
    setConfirming(true);
    setConfirmError('');
    try {
      const result = await confirmAiDraft(assignmentId, previous);
      savedRef.current = result.answer;
      setSaved(result.answer);
      // The comment now carries the confirmed tag. Typing that arrived
      // meanwhile is kept; otherwise the box shows the confirmed comment,
      // so a later save cannot write the unreviewed tag back.
      if (sameDraft(draftRef.current, draftFor(previous)))
        replaceDraft(draftFor(result.answer));
      cache(result.answer);
      return true;
    } catch (caught) {
      setConfirmError(errorMessage(caught));
      return false;
    } finally {
      setConfirming(false);
    }
  }

  /** Save any change now. With `advance`, also go on to the next answer to
   * grade: this is save-and-next. On an AI grade nobody reviewed it reads
   * Confirm & next: once the save is through, a grade the person left as
   * the AI had it is confirmed before moving on. A changed score or rubric
   * item needs no confirming; the server marks that save as reviewed. */
  async function persist(advance = false) {
    if (leaving || reloading) return;
    fail('');
    if (advance) setLeaving(true);
    const ok = (await flush()) && (!advance || (await confirmDraft()));
    setLeaving(false);
    if (!advance || !ok) return;
    if (onNext) onNext();
    // Staying put without a word looks as if nothing was saved.
    else setMessage('Saved. Nothing left to grade.');
  }

  async function reload() {
    cancelTimer();
    setReloadOpen(false);
    setReloading(true);
    try {
      const fresh = await client.fetchQuery({
        ...answerQuery(assignmentId, answer.submission_id, question.id),
        staleTime: 0,
      });
      pending.current = null;
      journal.clear();
      savedRef.current = fresh;
      setSaved(fresh);
      replaceDraft(draftFor(fresh));
      cache(fresh);
      fail('');
      setMessage('Saved answer reloaded.');
    } catch (cause) {
      fail(errorMessage(cause, 'Could not reload the answer. Try again.'));
    } finally {
      setReloading(false);
    }
  }

  function requestReload() {
    cancelTimer();
    if (hasChanges()) setReloadOpen(true);
    else void reload();
  }
  function discardAndLeave() {
    cancelTimer();
    pending.current = null;
    journal.clear();
    replaceDraft(draftFor(savedRef.current));
    fail('');
    blocker.proceed?.();
  }
  async function retryAndLeave() {
    fail('');
    setLeaving(true);
    if (await flush()) blocker.proceed?.();
    setLeaving(false);
  }

  function recover(value: Recovery) {
    cancelTimer();
    const base: Answer = {
      ...answer,
      revision: value.revision,
      context_revision: value.context,
      score_mode: value.base.manual ? 'manual' : 'rubric',
      rubric_labels: value.base.labels,
      analysis: value.base.analysis,
      points_awarded: value.base.score === '' ? null : Number(value.base.score),
    };
    savedRef.current = base;
    setSaved(base);
    replaceDraft(value.draft);
    pending.current = value.pending;
    setRecovered([]);
    try {
      storeDraft();
    } catch (cause) {
      fail(errorMessage(cause, 'Could not preserve this draft.'));
      return;
    }
    fail('Recovered your draft. Review it, then retry saving.');
  }

  async function resolveConflict(keepDraft: boolean) {
    if (!conflict) return;
    savedRef.current = conflict;
    setSaved(conflict);
    pending.current = null;
    if (!keepDraft) replaceDraft(draftFor(conflict));
    try {
      storeDraft();
    } catch (cause) {
      fail(errorMessage(cause, 'Could not preserve this draft.'));
      return;
    }
    setConflict(null);
    fail('');
    if (keepDraft) await flush();
    else {
      journal.clear();
      cache(savedRef.current);
    }
  }

  useGradingHotkeys(
    [
      ...rubricActions
        .slice(0, question.rubric.length)
        .map((action, index) => ({
          action,
          callback: () => choose(index),
        })),
      ...rubricNextActions
        .slice(0, question.rubric.length)
        .map((action, index) => ({
          action,
          callback: () => chooseAndNext(index),
        })),
      {
        action: 'focusScore',
        callback: () => scoreInput.current?.focus(),
        options: { requireReset: false },
      },
      {
        action: 'clearGrade',
        callback: clearScore,
      },
      {
        action: 'focusFeedback',
        callback: () => feedback.current?.focus(),
        // Focusing the textarea makes TanStack ignore the keyup needed to reset.
        options: { requireReset: false },
      },
      {
        action: 'save',
        callback: () => void persist(),
      },
      {
        action: 'saveAndNext',
        callback: () => void persist(true),
      },
    ],
    {
      enabled:
        !busy &&
        !paused &&
        !reloadOpen &&
        conflict === null &&
        assignedTo === null &&
        blocker.status !== 'blocked',
      ignoreInputs: true,
      requireReset: true,
    }
  );

  return {
    saved,
    draft,
    recovered,
    recover,
    conflict,
    resolveConflict,
    dismissConflict: () => setConflict(null),
    assignedTo,
    confirmAssigned,
    declineAssigned,
    persist,
    confirmDraft,
    confirming,
    confirmError,
    saving,
    feedback,
    scoreInput,
    message,
    error,
    dirty,
    validScore,
    score,
    busy,
    change,
    choose,
    clearScore,
    requestReload,
    reload,
    reloadOpen,
    setReloadOpen,
    blocker,
    discardAndLeave,
    retryAndLeave,
  };
}
