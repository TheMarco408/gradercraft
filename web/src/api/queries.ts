import { queryOptions } from '@tanstack/react-query';
import { useKeySaves } from '@/stores/key-saves';
import { ApiError, client, readData } from './client';
import type { components } from './schema';

export type Assignment = components['schemas']['Assignment'];
export type Answer = components['schemas']['Answer'];
export type Question = components['schemas']['Question'];
export type Submission = components['schemas']['Submission'];
export type FeedbackJob = components['schemas']['FeedbackJob'];
export type ScoreStatistics = components['schemas']['QuestionStatistics'];
export type AssignmentVersionStatistics =
  components['schemas']['AssignmentVersionStatistics'];

export function assignmentStatisticsQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'statistics'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/statistics', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}

export const feedbackJobsQuery = queryOptions({
  queryKey: ['feedback-jobs'],
  queryFn: async () => readData(await client.GET('/api/jobs')),
});

export async function retryFeedback(
  assignmentId: string,
  submissionId: number
) {
  await client.POST('/api/jobs/{assignment_id}/{submission_id}/retry', {
    params: {
      path: { assignment_id: assignmentId, submission_id: submissionId },
    },
  });
}

export async function downloadFeedback(
  assignmentId: string,
  submissionIds: number[]
) {
  return readData(
    await client.GET('/api/assignments/{assignment_id}/feedback', {
      params: {
        path: { assignment_id: assignmentId },
        query: { submission: submissionIds },
      },
      parseAs: 'blob',
    })
  );
}

export type AssignmentSummary = components['schemas']['AssignmentSummary'];

export const assignmentSummariesQuery = queryOptions({
  queryKey: ['assignment-summaries'],
  queryFn: async ({ signal }) =>
    readData(await client.GET('/api/assignment-summaries', { signal })),
});

export const assignmentsQuery = queryOptions({
  queryKey: ['assignments'],
  // Navigation and route loaders share this request across observer unmounts.
  queryFn: async () => readData(await client.GET('/api/assignments')),
});

export function submissionsQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'submissions'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/submissions', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}

/** Mark a submission as turned in late, or take the mark off. */
export async function setLate(
  assignmentId: string,
  submissionId: number,
  late: boolean
) {
  return readData(
    await client.PUT(
      '/api/assignments/{assignment_id}/submissions/{submission_id}/late',
      {
        params: {
          path: { assignment_id: assignmentId, submission_id: submissionId },
        },
        body: { late },
      }
    )
  );
}

export function questionsQuery(assignmentId: string, submissionId: number) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'questions', submissionId],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET(
          '/api/assignments/{assignment_id}/submissions/{submission_id}/questions',
          {
            params: {
              path: {
                assignment_id: assignmentId,
                submission_id: submissionId,
              },
            },
            signal,
          }
        )
      ),
  });
}

export function submissionAnswersQuery(
  assignmentId: string,
  submissionId: number
) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'answers', submissionId],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET(
          '/api/assignments/{assignment_id}/submissions/{submission_id}/answers',
          {
            params: {
              path: {
                assignment_id: assignmentId,
                submission_id: submissionId,
              },
            },
            signal,
          }
        )
      ),
  });
}

export function answerQuery(
  assignmentId: string,
  submissionId: number,
  questionId: string
) {
  return queryOptions({
    queryKey: [
      'assignments',
      assignmentId,
      'answers',
      submissionId,
      questionId,
    ],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET(
          '/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}',
          {
            params: {
              path: {
                assignment_id: assignmentId,
                submission_id: submissionId,
                question_id: questionId,
              },
            },
            signal,
          }
        )
      ),
    retry: (count, error) =>
      !(error instanceof ApiError && error.status === 404) && count < 1,
  });
}

export type QAPreview = components['schemas']['QAPreview'];
export type QuestionEdit = components['schemas']['QuestionEdit'];
export type VisualEditResult = components['schemas']['VisualEditResult'];
export type QuestionEdits = components['schemas']['QuestionEdits'];
/** A draft from the question editor, with the edits that made it from `base`. */
export type VisualChange = VisualEditResult & {
  made?: { base: string } & QuestionEdits;
};
export type DocumentEdit = components['schemas']['DocumentEdit'];

export async function editAssignmentDraft(
  qaMarkdown: string,
  edits: QuestionEdit[],
  metadata: DocumentEdit | null,
  signal: AbortSignal
) {
  return readData(
    await client.POST('/api/drafts/edit', {
      body: { qa_markdown: qaMarkdown, edits, metadata },
      signal,
    })
  );
}

export function assignmentQAQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'qa'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/qa', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}

export async function previewAssignment(
  qaMarkdown: string,
  signal: AbortSignal
) {
  return readData(
    await client.POST('/api/drafts/preview', {
      body: { qa_markdown: qaMarkdown },
      signal,
    })
  );
}

export async function createAssignment(qaMarkdown: string) {
  return readData(
    await client.POST('/api/assignments', {
      body: { qa_markdown: qaMarkdown },
    })
  );
}

export async function previewAssignmentPdf(
  qaMarkdown: string,
  version: string,
  signal: AbortSignal,
  styleId?: string | null
) {
  return readData(
    await client.POST('/api/drafts/pdf', {
      body: { qa_markdown: qaMarkdown, version, style_id: styleId ?? null },
      signal,
      parseAs: 'blob',
    })
  );
}

export type AssignmentLayout = components['schemas']['AssignmentLayout'];
export type LayoutBox = components['schemas']['LayoutBox'];

/** Where each question and the header fall on the pages of the PDF. */
export async function previewAssignmentLayout(
  qaMarkdown: string,
  version: string,
  signal: AbortSignal,
  styleId?: string | null
) {
  const layout = readData(
    await client.POST('/api/drafts/layout', {
      body: { qa_markdown: qaMarkdown, version, style_id: styleId ?? null },
      signal,
    })
  );
  return layout as AssignmentLayout;
}

export async function savedAssignmentPdf(
  assignmentId: string,
  version: string,
  signal: AbortSignal
) {
  return readData(
    await client.GET('/api/assignments/{assignment_id}/pdf', {
      params: { path: { assignment_id: assignmentId }, query: { version } },
      signal,
      parseAs: 'blob',
    })
  );
}

export function assignmentSourceQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'source'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/source', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}

/**
 * Save the answer key. On a graded assignment the server carries the grades
 * along; a save that changed grades is remembered for Undo unless
 * `remember` is false (the Undo itself).
 */
export async function updateAssignment(
  assignmentId: string,
  qaMarkdown: string,
  expectedQaMarkdown: string,
  {
    remember = true,
    questionEdits,
  }: {
    remember?: boolean;
    /** The question editor's edits that made `qaMarkdown` from
     * `expectedQaMarkdown`: lets an assignment with an outline add, remove or
     * reorder questions, its boxes moving with them. */
    questionEdits?: QuestionEdits;
  } = {}
) {
  const saved = readData(
    await client.PUT('/api/assignments/{assignment_id}', {
      params: { path: { assignment_id: assignmentId } },
      body: {
        qa_markdown: qaMarkdown,
        expected_qa_markdown: expectedQaMarkdown,
        question_edits: questionEdits ?? null,
      },
    })
  );
  if (remember && saved.regraded)
    useKeySaves.getState().record({
      assignmentId,
      regraded: saved.regraded,
      before: expectedQaMarkdown,
      after: qaMarkdown,
    });
  return saved;
}

export type RubricItem = components['schemas']['QARubricItem-Input'];
export type RubricEditResult = components['schemas']['RubricEditResult'];

export async function saveRubric(
  assignmentId: string,
  questionId: string,
  body: components['schemas']['RubricEdit']
) {
  return readData(
    await client.PUT(
      '/api/assignments/{assignment_id}/questions/{question_id}/rubric',
      {
        params: {
          path: { assignment_id: assignmentId, question_id: questionId },
        },
        body,
      }
    )
  );
}

export async function planRubricDraft(
  assignmentId: string,
  questionId: string,
  version: string | null,
  signal: AbortSignal
) {
  return readData(
    await client.GET(
      '/api/assignments/{assignment_id}/questions/{question_id}/rubric/draft/plan',
      {
        signal,
        params: {
          path: { assignment_id: assignmentId, question_id: questionId },
          query: { version },
        },
      }
    )
  );
}

export type RubricDraftResult = components['schemas']['RubricDraftResult'];

export async function draftRubric(
  assignmentId: string,
  questionId: string,
  body: components['schemas']['RubricDraftInput'],
  signal: AbortSignal
) {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/questions/{question_id}/rubric/draft',
      {
        signal,
        params: {
          path: { assignment_id: assignmentId, question_id: questionId },
        },
        body,
      }
    )
  );
}

export type AnswerField = components['schemas']['AnswerFieldInfo'];

/** Every question (or part) of the answer key that takes an answer. */
export function answerFieldsQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'answer-fields'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/answer-fields', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}

export type KeyCheck = components['schemas']['KeyCheckResult'];
export type KeyProblem = components['schemas']['KeyProblem'];

/** What `check_key` finds wrong with the answer key, by question. */
export function keyCheckQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'key-check'],
    queryFn: async ({ signal }) =>
      readData(
        await client.GET('/api/assignments/{assignment_id}/key-check', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ),
  });
}

export async function deleteAssignment(assignmentId: string) {
  await client.DELETE('/api/assignments/{assignment_id}', {
    params: { path: { assignment_id: assignmentId } },
  });
}

export type GradeEdit = components['schemas']['GradeEdit'];

export async function saveAnswer(
  assignmentId: string,
  submissionId: number,
  questionId: string,
  body: GradeEdit
) {
  return readData(
    await client.PUT(
      '/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}',
      {
        params: {
          path: {
            assignment_id: assignmentId,
            submission_id: submissionId,
            question_id: questionId,
          },
        },
        body,
      }
    )
  );
}

export type DraftJob = components['schemas']['DraftJob'];
export type QuestionRun = components['schemas']['QuestionRun'];

export function aiDraftJobQuery(assignmentId: string) {
  return queryOptions({
    queryKey: ['assignments', assignmentId, 'ai-drafts'],
    queryFn: async ({ signal }) =>
      (
        await client.GET('/api/assignments/{assignment_id}/ai-drafts', {
          params: { path: { assignment_id: assignmentId } },
          signal,
        })
      ).data ?? null,
    refetchInterval: (query) =>
      query.state.data?.status === 'starting' ||
      query.state.data?.status === 'running' ||
      query.state.data?.status === 'cancelling'
        ? 1000
        : false,
  });
}

export async function planAiDrafts(assignmentId: string) {
  return readData(
    await client.GET('/api/assignments/{assignment_id}/ai-drafts/plan', {
      params: { path: { assignment_id: assignmentId } },
    })
  );
}

export async function startAiDrafts(assignmentId: string) {
  return readData(
    await client.POST('/api/assignments/{assignment_id}/ai-drafts', {
      params: { path: { assignment_id: assignmentId } },
    })
  );
}

export async function cancelAiDrafts(assignmentId: string) {
  await client.POST('/api/assignments/{assignment_id}/ai-drafts/cancel', {
    params: { path: { assignment_id: assignmentId } },
  });
}

export async function dismissAiDrafts(assignmentId: string) {
  await client.DELETE('/api/assignments/{assignment_id}/ai-drafts', {
    params: { path: { assignment_id: assignmentId } },
  });
}

export async function confirmAiDraft(assignmentId: string, answer: Answer) {
  return readData(
    await client.POST(
      '/api/assignments/{assignment_id}/submissions/{submission_id}/answers/{question_id}/ai-review',
      {
        params: {
          path: {
            assignment_id: assignmentId,
            submission_id: answer.submission_id,
            question_id: answer.question.id,
          },
        },
        body: {
          expected_revision: answer.revision,
          expected_context_revision: answer.context_revision,
        },
      }
    )
  );
}
