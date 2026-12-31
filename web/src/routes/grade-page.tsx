/**
 * The Grade page: one answer at a time, with its question, rubric and
 * feedback, and the controls to move between questions and submissions.
 * `AnswerView` draws the answer itself, in the layout the grader chose.
 */
import { useMemo, useRef, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Link, useRouterState } from '@tanstack/react-router';
import { ChevronLeft, ChevronRight, CircleCheck, PenLine } from 'lucide-react';
import {
  useGradingShortcutHints,
  useGradingHotkeys,
} from '@/hooks/use-grading-hotkeys';
import {
  aiDraftJobQuery,
  submissionsQuery,
  answerQuery,
  type Submission,
} from '@/api/queries';
import { authQuery } from '@/api/auth';
import { usePreloadResponses } from '@/hooks/use-preload-responses';
import { questionAssignmentsQuery } from '@/api/question-assignments';
import { AssignGraders } from '@/components/assign-graders';
import { firstUngraded, nextUngraded, scoreCredit } from '@/lib/grading';
import { questionNumber } from '@/lib/question-number';
import { shareColor } from '@/lib/credit-colors';
import { submissionIdentity } from '@/lib/submission-identity';
import { switchGradingLayout, usePreferences } from '@/stores/preferences';
import {
  validateGradingSearch,
  type GradingSearch,
} from '@/routes/assignment-data';
import { gradeRoute } from '@/router';
import { AnswerView } from '@/components/answer-view';
import { GradeNextButton } from '@/components/grade-next-button';
import { AiDrafts, QuestionAiStatus } from '@/components/ai-drafts';
import { MarkAnswers, OwnPaperNotice } from '@/components/paper-boxes';
import { questionAiLabel } from '@/lib/ai-draft';
import { GradingShortcuts } from '@/components/grading-shortcuts';
import { AnonymousGrading } from '@/components/anonymous-grading';
import { LoadingIndicator } from '@/components/loading';
import { PageHeading } from '@/components/page-heading';
import { Button } from '@/components/ui/button';
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from '@/components/ui/empty';
import { Label } from '@/components/ui/label';
import type { GradingAction } from '@/lib/grading-shortcuts';
import {
  Select,
  SelectTrigger,
  SelectValue,
  SelectContent,
  SelectItem,
} from '@/components/ui/select';

function SubmissionLabel({
  submission,
  anonymous,
}: {
  submission: Submission;
  anonymous: boolean;
}) {
  const { name, detail } = submissionIdentity(submission, anonymous);
  return (
    <>
      <span className="truncate">{name}</span>
      {detail && (
        <span className="shrink-0 text-muted-foreground">{detail}</span>
      )}
    </>
  );
}

/** The open submission's points so far, colored by share (Modern style). */
function SubmissionTotal({
  submission,
  questions,
}: {
  submission: Submission;
  questions: { id: string; possible_points: number }[];
}) {
  let earned = 0;
  let possible = 0;
  let graded = 0;
  let answered = 0;
  for (const item of questions) {
    if (!(item.id in submission.question_scores)) continue;
    answered += 1;
    possible += item.possible_points;
    const value = submission.question_scores[item.id];
    if (value !== null) {
      earned += value;
      graded += 1;
    }
  }
  const share = possible ? Math.min(100, (earned / possible) * 100) : 0;
  const shown = Math.round(earned * 100) / 100;
  return (
    <div
      className="grid min-w-32 gap-1 text-sm tabular-nums"
      // Bands, not exact credit: 49 of 50 reads as doing well, not as partial.
      style={
        graded
          ? ({ '--credit': shareColor(share / 100) } as React.CSSProperties)
          : undefined
      }
      title={`${graded} of ${answered} answers graded`}
    >
      <span className="flex items-baseline gap-1.5">
        <span className="text-muted-foreground">Total</span>
        <span key={shown} className="gc-appear font-semibold">
          {shown}
        </span>
        <span className="text-muted-foreground">/ {possible}</span>
      </span>
      <span className="score-meter" aria-hidden="true">
        <span className="gc-meter-fill" style={{ width: `${share}%` }} />
      </span>
    </div>
  );
}

export default function GradePage({
  data,
}: {
  data: typeof gradeRoute.types.loaderData;
}) {
  const { assignment, submission, questions, question } = data;
  const anonymous = usePreferences((state) => state.anonymousGrading);
  const modern = usePreferences((state) => state.interfaceStyle === 'modern');
  const split = usePreferences((state) => state.gradingLayout === 'split');
  const identity = submission && submissionIdentity(submission, anonymous);
  const { data: submissions, dataUpdatedAt } = useQuery({
    ...submissionsQuery(assignment.id),
    initialData: data.submissions,
  });
  const { data: answer } = useQuery({
    ...answerQuery(assignment.id, submission?.id ?? 0, question?.id ?? ''),
    enabled: Boolean(data.answer),
    initialData: data.answer ?? undefined,
    refetchOnWindowFocus: false,
  });
  // The grading panel's save-and-next, for the main button below: on an AI
  // grade nobody reviewed it is Confirm & next.
  const advance = useRef<(() => void) | null>(null);
  const { data: aiJob } = useQuery(aiDraftJobQuery(assignment.id));
  // Dividing grading only exists when people sign in (one person is never asked).
  const { data: auth } = useQuery(authQuery);
  const me = auth?.enabled ? (auth.user?.email ?? null) : null;
  const { data: divided } = useQuery({
    ...questionAssignmentsQuery(assignment.id),
    enabled: auth?.enabled === true,
  });
  const assigned = divided?.assignments ?? {};
  const hasMine = me !== null && Object.values(assigned).includes(me);
  const [mineOnly, setMineOnly] = useState(false);
  const visibleQuestions =
    mineOnly && hasMine
      ? data.questions.filter(
          (item) => assigned[item.id] === me || item.id === data.question?.id
        )
      : data.questions;
  const navigating = useRouterState({ select: (state) => state.isLoading });
  const { shortcut, shortcutAria } = useGradingShortcutHints();
  const hint = (label: string, action: GradingAction) =>
    shortcut(action) ? `${label} (${shortcut(action)})` : label;
  const navigate = gradeRoute.useNavigate();
  const pendingSelection = useRouterState({
    select: (state) => {
      const path = `/assignments/${assignment.id}/grade`;
      return state.isLoading &&
        state.location.pathname === path &&
        state.resolvedLocation?.pathname === path
        ? validateGradingSearch(state.location.search)
        : undefined;
    },
  });
  const loadingSubmission =
    pendingSelection !== undefined &&
    (pendingSelection.submission ?? submissions[0]?.id) !== submission?.id;
  const loadingQuestion =
    pendingSelection !== undefined &&
    !loadingSubmission &&
    (pendingSelection.question ?? questions[0]?.id) !== question?.id;
  const index = submissions.findIndex((item) => item.id === submission?.id);
  const previous = index > 0 ? submissions[index - 1] : undefined;
  const next = index >= 0 ? submissions[index + 1] : undefined;

  const questionIndex = visibleQuestions.findIndex(
    (item) => item.id === question?.id
  );
  const previousQuestion =
    questionIndex > 0 ? visibleQuestions[questionIndex - 1] : undefined;
  const nextQuestion =
    questionIndex >= 0 ? visibleQuestions[questionIndex + 1] : undefined;
  const ungraded =
    submission && question
      ? nextUngraded(submissions, submission.id, question.id)
      : undefined;
  // Where saving goes on: the next student for this question, or, once it is
  // finished, the next question that still needs grading.
  const upNext =
    ungraded && question
      ? { submission: ungraded.id, question: question.id }
      : question &&
        firstUngraded(submissions, {
          after: question.id,
          include:
            mineOnly && hasMine ? (id) => assigned[id] === me : undefined,
        });
  // The next paper in order and the next one still to grade, usually the same.
  usePreloadResponses(
    assignment.id,
    question
      ? [
          next && { submission: next.id, question: question.id },
          upNext && upNext.submission !== next?.id ? upNext : undefined,
        ]
      : [],
    dataUpdatedAt
  );
  const progress = useMemo(
    () =>
      new Map(
        questions.map(({ id }) => {
          const applicable = submissions.filter(
            (item) => id in item.question_scores
          );
          const graded = applicable.filter(
            (item) => item.question_scores[id] !== null
          ).length;
          return [id, { graded, total: applicable.length }];
        })
      ),
    [questions, submissions]
  );
  const { graded, total } = (question && progress.get(question.id)) ?? {
    graded: 0,
    total: 0,
  };
  const gradedPercentage = total ? Math.round((graded / total) * 100) : 0;

  function selectQuestion(id: string) {
    selectResponse({ submission: submission?.id, question: id });
  }

  function selectResponse(search: GradingSearch) {
    void navigate({
      to: '/assignments/$assignmentId/grade',
      params: { assignmentId: assignment.id },
      search,
      resetScroll: false,
    });
  }

  function selectSubmission(id: number) {
    selectResponse({ submission: id, question: question?.id });
  }

  useGradingHotkeys(
    [
      {
        action: 'nextSubmission',
        callback: () => next && selectSubmission(next.id),
      },
      {
        action: 'previousSubmission',
        callback: () => previous && selectSubmission(previous.id),
      },
      {
        action: 'nextUngraded',
        callback: () => ungraded && selectSubmission(ungraded.id),
      },
      {
        action: 'previousQuestion',
        callback: () => previousQuestion && selectQuestion(previousQuestion.id),
      },
      {
        action: 'nextQuestion',
        callback: () => nextQuestion && selectQuestion(nextQuestion.id),
      },
      { action: 'switchLayout', callback: switchGradingLayout },
    ],
    {
      enabled: Boolean(submission) && !navigating,
      ignoreInputs: true,
      requireReset: true,
    }
  );

  const primary = (
    <GradeNextButton
      answer={data.answer ? (answer ?? data.answer) : null}
      navigating={navigating}
      onNextUngraded={ungraded && (() => selectSubmission(ungraded.id))}
      onNextQuestion={
        graded === total && nextQuestion
          ? () => selectQuestion(nextQuestion.id)
          : undefined
      }
      onConfirmAndNext={() => advance.current?.()}
    />
  );
  /** How much of this question is graded, in words and as a bar. */
  const questionProgress = (
    <div className="grid gap-1.5">
      <div className="flex items-baseline justify-between gap-4 text-xs text-muted-foreground tabular-nums">
        <span>
          {graded} of {total} graded
        </span>
        {total > 0 && graded === total ? (
          <span className="flex items-baseline gap-1">
            <CircleCheck
              className="size-3.5 self-center text-chart-1"
              aria-hidden="true"
            />
            Complete
          </span>
        ) : (
          <span>{gradedPercentage}%</span>
        )}
      </div>
      <div
        className="h-1.5 overflow-hidden rounded-full bg-chart-1/15"
        aria-hidden="true"
      >
        <div
          className={`gc-meter-fill h-full rounded-full ${modern ? (graded === total && total > 0 ? 'bg-success' : 'bg-primary') : 'bg-chart-1'}`}
          style={{ width: `${gradedPercentage}%` }}
        />
      </div>
    </div>
  );
  const questionHeader = question && (
    <div className="grid gap-2">
      <div className="flex min-w-0 items-center gap-1">
        <Label htmlFor="question" className="sr-only">
          Question
        </Label>
        <Select
          value={question.id}
          disabled={navigating}
          onValueChange={(id) => {
            if (id !== null) selectQuestion(id);
          }}
        >
          <SelectTrigger
            id="question"
            title={`Question ${questionNumber(question.id)}`}
            className="-ms-2.5 min-h-11 min-w-0 border-transparent text-base font-semibold hover:bg-muted dark:bg-transparent"
          >
            <SelectValue className="min-w-0">
              <span className="truncate">{`Question ${questionNumber(question.id)}`}</span>
            </SelectValue>
          </SelectTrigger>
          <SelectContent
            align="start"
            className="w-auto max-w-[min(var(--available-width),32rem)] min-w-(--anchor-width)"
          >
            {visibleQuestions.map((item) => {
              const counts = progress.get(item.id);
              const ai = questionAiLabel(
                aiJob?.questions.find((run) => run.question_id === item.id)
              );
              return (
                <SelectItem
                  key={item.id}
                  value={item.id}
                  className="[&>div]:min-w-0 [&>div]:shrink"
                >
                  <span className="truncate">
                    Question {questionNumber(item.id)} · {item.possible_points}{' '}
                    points
                    {assigned[item.id] && ` · ${assigned[item.id]}`}
                  </span>
                  {counts && (
                    <span className="ms-auto flex shrink-0 items-center gap-2 ps-4 text-muted-foreground tabular-nums">
                      {ai && `${ai} · `}
                      {counts.graded} of {counts.total} graded
                      {modern && counts.total > 0 && (
                        <span
                          className="score-meter w-12"
                          data-credit={
                            counts.graded === counts.total ? 'full' : 'bonus'
                          }
                          aria-hidden="true"
                        >
                          <span
                            className="gc-meter-fill"
                            style={{
                              width: `${(counts.graded / counts.total) * 100}%`,
                            }}
                          />
                        </span>
                      )}
                    </span>
                  )}
                </SelectItem>
              );
            })}
          </SelectContent>
        </Select>
        <LoadingIndicator loading={loadingQuestion} label="Loading question" />
        {/* The split layout has less height: the bar shares this line. */}
        <div className="min-w-24 flex-1 px-2">{split && questionProgress}</div>
        <Button
          variant="ghost"
          className="size-11"
          aria-label="Previous question"
          title={hint('Previous question', 'previousQuestion')}
          aria-keyshortcuts={shortcutAria('previousQuestion')}
          disabled={!previousQuestion || navigating}
          onClick={() =>
            previousQuestion && selectQuestion(previousQuestion.id)
          }
        >
          <ChevronLeft aria-hidden="true" />
        </Button>
        <Button
          variant="ghost"
          className="size-11"
          aria-label="Next question"
          title={hint('Next question', 'nextQuestion')}
          aria-keyshortcuts={shortcutAria('nextQuestion')}
          disabled={!nextQuestion || navigating}
          onClick={() => nextQuestion && selectQuestion(nextQuestion.id)}
        >
          <ChevronRight aria-hidden="true" />
        </Button>
      </div>
      <QuestionAiStatus assignmentId={assignment.id} questionId={question.id} />
      {auth?.enabled && (assigned[question.id] || hasMine) && (
        <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 text-sm">
          <p className="text-muted-foreground" data-testid="question-assignee">
            {assigned[question.id]
              ? assigned[question.id] === me
                ? 'Assigned to you'
                : `Assigned to ${assigned[question.id]}`
              : 'Not assigned'}
          </p>
          {hasMine && (
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                className="size-4 accent-primary"
                checked={mineOnly}
                onChange={(event) => setMineOnly(event.target.checked)}
              />
              My questions
            </label>
          )}
        </div>
      )}
      {!split && questionProgress}
    </div>
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PageHeading
        className={submission && 'mb-4'}
        title="Grade"
        actions={
          <div className="flex flex-wrap items-center justify-end gap-2">
            <AnonymousGrading />
            <AssignGraders assignmentId={assignment.id} />
            {submission && (
              <MarkAnswers
                key={submission.id}
                assignmentId={assignment.id}
                submissionId={submission.id}
                questionId={question?.id}
              />
            )}
            <AiDrafts assignmentId={assignment.id} />
            <GradingShortcuts />
          </div>
        }
      />
      {submission ? (
        <>
          {submissions[index]?.own_paper === 'unchecked' && (
            <OwnPaperNotice
              key={submission.id}
              assignmentId={assignment.id}
              submissionId={submission.id}
              questionId={question?.id}
            />
          )}
          {question ? (
            <AnswerView
              // Not the question: the full paper stays open between questions.
              key={submission.id}
              assignmentId={assignment.id}
              navigating={navigating}
              onNext={upNext ? () => selectResponse(upNext) : undefined}
              submissionId={submission.id}
              // The answer carries the question it is graded against, and is
              // refreshed when a rubric is edited; the route's copy is not.
              question={(data.answer && answer?.question) || question}
              answer={data.answer ? (answer ?? data.answer) : null}
              header={questionHeader}
              advanceRef={advance}
            />
          ) : (
            <p className="flex-1 border-t py-8 text-muted-foreground">
              No questions available for this submission.
            </p>
          )}
          <div className="sticky bottom-0 z-10 flex flex-wrap items-center gap-x-3 gap-y-2 border-t bg-background py-3 lg:static lg:pb-0">
            <Label htmlFor="submission" className="sr-only">
              Submission
            </Label>
            <Select
              value={submission.id}
              disabled={navigating}
              onValueChange={(id) => {
                if (id !== null) selectSubmission(id);
              }}
            >
              <SelectTrigger
                id="submission"
                title={[identity?.name, identity?.detail]
                  .filter(Boolean)
                  .join(' · ')}
                className="min-h-11 min-w-0 flex-1 text-sm sm:w-72 sm:flex-none"
              >
                <SelectValue className="min-w-0">
                  <SubmissionLabel
                    submission={submission}
                    anonymous={anonymous}
                  />
                </SelectValue>
                <LoadingIndicator
                  loading={loadingSubmission}
                  label="Loading submission"
                />
              </SelectTrigger>
              <SelectContent
                align="start"
                side="top"
                className="w-auto max-w-[min(var(--available-width),32rem)] min-w-(--anchor-width)"
              >
                {submissions.map((item) => (
                  <SelectItem
                    key={item.id}
                    value={item.id}
                    className="[&>div]:min-w-0 [&>div]:shrink"
                  >
                    <SubmissionLabel submission={item} anonymous={anonymous} />
                    {question && (
                      <span className="ms-auto flex shrink-0 items-center gap-2 ps-4 text-muted-foreground tabular-nums">
                        {modern &&
                          item.question_scores[question.id] != null && (
                            <span
                              className="credit-dot"
                              data-credit={
                                scoreCredit(
                                  item.question_scores[question.id] ?? null,
                                  question.possible_points
                                ) ?? undefined
                              }
                              aria-hidden="true"
                            />
                          )}
                        {!(question.id in item.question_scores)
                          ? 'No response'
                          : item.question_scores[question.id] === null
                            ? 'Ungraded'
                            : `${item.question_scores[question.id]} / ${question.possible_points}`}
                      </span>
                    )}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <span className="text-sm whitespace-nowrap text-muted-foreground tabular-nums">
              {index + 1} of {submissions.length}
            </span>
            {modern && submissions[index] && (
              <SubmissionTotal
                submission={submissions[index]}
                questions={questions}
              />
            )}
            <div className="flex w-full gap-2 sm:ms-auto sm:w-auto">
              <Button
                variant="outline"
                className="max-sm:w-11 max-sm:px-0"
                title={hint('Previous submission', 'previousSubmission')}
                aria-keyshortcuts={shortcutAria('previousSubmission')}
                disabled={!previous || navigating}
                onClick={() => previous && selectSubmission(previous.id)}
              >
                <ChevronLeft aria-hidden="true" />
                <span className="max-sm:sr-only">Previous</span>
              </Button>
              <Button
                variant="outline"
                className="max-sm:w-11 max-sm:px-0"
                title={hint('Next submission', 'nextSubmission')}
                aria-keyshortcuts={shortcutAria('nextSubmission')}
                disabled={!next || navigating}
                onClick={() => next && selectSubmission(next.id)}
              >
                <span className="max-sm:sr-only">Next</span>
                <ChevronRight aria-hidden="true" />
              </Button>
              {primary}
            </div>
          </div>
        </>
      ) : (
        <Empty className="border py-16">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <PenLine />
            </EmptyMedia>
            <EmptyTitle>Nothing to grade yet</EmptyTitle>
            <EmptyDescription>
              Answers show up here once scans are split into submissions.
            </EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button
              render={
                <Link
                  to="/assignments/$assignmentId/submissions"
                  params={{ assignmentId: assignment.id }}
                />
              }
            >
              Go to submissions
            </Button>
          </EmptyContent>
        </Empty>
      )}
    </div>
  );
}
