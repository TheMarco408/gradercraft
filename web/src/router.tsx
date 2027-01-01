import {
  createRootRouteWithContext,
  createRoute,
  createRouter,
  lazyRouteComponent,
  notFound,
  redirect,
} from '@tanstack/react-router';
import type { QueryClient } from '@tanstack/react-query';
import { OverviewPage, ScansPage, GradePage } from './lib/workspace-pages';
import {
  assignmentsQuery,
  assignmentSummariesQuery,
  assignmentSourceQuery,
  answerFieldsQuery,
  keyCheckQuery,
  assignmentQAQuery,
  assignmentStatisticsQuery,
  submissionAnswersQuery,
  submissionsQuery,
} from './api/queries';
import { authQuery, admitted, isInstructor } from './api/auth';
import { assistantQuery } from './api/assistant';
import { outlineQuery } from './api/outline';
import { rosterQuery } from './api/roster';
import { scansQuery } from './api/scans';
import { staffQuery } from './api/staff';
import { coursesQuery, workspaceQuery } from './api/workspace';
import { workspaceBase } from './api/client';
import {
  loadAssignment,
  requireAssignment,
  validateGradingSearch,
} from './routes/assignment-data';
import {
  AssignmentLoading,
  AssignmentsLoading,
  CoursesLoading,
  GradeLoading,
  PeopleLoading,
} from './components/loading';
import { RouteError, RouteNotFound } from './components/route-error';
import { usePreferences } from './stores/preferences';

const rootRoute = createRootRouteWithContext<{
  queryClient: QueryClient;
}>()({
  // Not-found pages under an assignment need it on first render; assignment pages report load errors.
  loader: async ({ context, location }) => {
    if (!workspaceBase && location.pathname.startsWith('/assignments'))
      throw redirect({ to: '/courses' });
    if (
      workspaceBase &&
      location.pathname.slice(workspaceBase.length).startsWith('/assignments/')
    )
      await context.queryClient
        .ensureQueryData(assignmentsQuery)
        .catch(() => undefined);
  },
  notFoundComponent: RouteNotFound,
  component: lazyRouteComponent(() => import('./components/root-layout')),
});

async function loadRoster(queryClient: QueryClient) {
  const auth = await queryClient.ensureQueryData(authQuery);
  return workspaceBase && isInstructor(auth)
    ? queryClient.fetchQuery({ ...rosterQuery, staleTime: 0 })
    : null;
}

async function canOpenCourses(queryClient: QueryClient) {
  const auth = await queryClient
    .ensureQueryData(authQuery)
    .catch(() => undefined);
  return auth ? admitted(auth) : false;
}

export const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/',
  beforeLoad: async ({ context }) => {
    // Outside a course this is the start-up page, which can be skipped in
    // Course settings. Someone who must sign in still sees it: the courses
    // page would send them straight back here.
    if (workspaceBase || !usePreferences.getState().skipStartPage) return;
    if (await canOpenCourses(context.queryClient))
      throw redirect({ to: '/courses', replace: true });
  },
  loader: ({ context }) =>
    workspaceBase
      ? context.queryClient.fetchQuery({
          ...assignmentSummariesQuery,
          staleTime: 0,
        })
      : null,
  pendingComponent: AssignmentsLoading,
  component: lazyRouteComponent(() => import('./routes/index-page')),
  errorComponent: RouteError,
});

export const coursesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/courses',
  validateSearch: (search: Record<string, unknown>): { term?: string } => ({
    term:
      typeof search.term === 'string' && search.term ? search.term : undefined,
  }),
  beforeLoad: async ({ context }) => {
    if (!(await canOpenCourses(context.queryClient)))
      throw redirect({ to: '/' });
  },
  // The page shows its own error and retry for a failed load.
  loader: ({ context }) =>
    context.queryClient.ensureQueryData(coursesQuery).catch(() => undefined),
  pendingComponent: CoursesLoading,
  component: lazyRouteComponent(() => import('./routes/workspace-list')),
  errorComponent: RouteError,
});

export const assignmentsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments',
  loader: ({ context }) =>
    context.queryClient.fetchQuery({
      ...assignmentSummariesQuery,
      staleTime: 0,
    }),
  component: lazyRouteComponent(() => import('./routes/assignments-page')),
  pendingComponent: AssignmentsLoading,
  errorComponent: RouteError,
});

export const newAssignmentRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/new',
  validateSearch: (search: Record<string, unknown>): { write?: true } => ({
    write: search.write === true || search.write === 'true' ? true : undefined,
  }),
  component: lazyRouteComponent(() => import('./routes/new-assignment-page')),
  errorComponent: RouteError,
});

export const gradeRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId/grade',
  validateSearch: validateGradingSearch,
  loaderDeps: ({ search }) => search,
  remountDeps: ({ params }) => params.assignmentId,
  loader: async ({ context, params, deps }) => {
    const [data] = await Promise.all([
      loadAssignment(context.queryClient, params.assignmentId, deps),
      GradePage.preload?.(),
    ]);
    return data;
  },
  pendingComponent: GradeLoading,
  // Keep the current response and controls usable until navigation finishes.
  pendingMs: Infinity,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

export const scansRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId/scans',
  remountDeps: ({ params }) => params.assignmentId,
  loader: async ({ context, params: { assignmentId } }) => {
    const page = ScansPage.preload?.();
    const assignment = await requireAssignment(
      context.queryClient,
      assignmentId
    );
    const [scans, qa, outline] = await Promise.all([
      context.queryClient.fetchQuery(scansQuery(assignmentId)),
      context.queryClient.ensureQueryData(assignmentQAQuery(assignmentId)),
      context.queryClient.fetchQuery({
        ...outlineQuery(assignmentId),
        staleTime: 0,
      }),
      page,
    ]);
    return {
      assignment,
      scans,
      versions: Object.keys(qa.document.version_questions ?? {}),
      unoutlined: outline.versions.filter(
        (version) => !outline.versions_with_regions.includes(version)
      ),
    };
  },
  pendingComponent: AssignmentLoading,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

/** What the pages that edit the answer key need: the key as text and parsed,
 * its answer fields and check, and what decides whether it is locked. */
async function loadAnswerKey(queryClient: QueryClient, assignmentId: string) {
  const assignment = await requireAssignment(queryClient, assignmentId);
  const [qa, scans, submissions, source, outline] = await Promise.all([
    queryClient.fetchQuery({
      ...assignmentQAQuery(assignmentId),
      staleTime: 0,
    }),
    queryClient.fetchQuery(scansQuery(assignmentId)),
    queryClient.fetchQuery({
      ...submissionsQuery(assignmentId),
      staleTime: 0,
    }),
    queryClient.fetchQuery({
      ...assignmentSourceQuery(assignmentId),
      staleTime: 0,
    }),
    queryClient.fetchQuery({
      ...outlineQuery(assignmentId),
      staleTime: 0,
    }),
    // Read by the page itself: the answer fields and the key check.
    queryClient.fetchQuery({
      ...answerFieldsQuery(assignmentId),
      staleTime: 0,
    }),
    queryClient.fetchQuery({
      ...keyCheckQuery(assignmentId),
      staleTime: 0,
    }),
  ]);
  return { assignment, qa, scans, submissions, source, outline };
}

export const overviewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId',
  remountDeps: ({ params }) => params.assignmentId,
  loader: async ({ context, params: { assignmentId } }) => {
    const page = OverviewPage.preload?.();
    const data = await loadAnswerKey(context.queryClient, assignmentId);
    await page;
    return data;
  },
  pendingComponent: AssignmentLoading,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

/** The questions, as students see them. The paper of an assignment printed
 * from the teacher's own PDF is not made from them, so it has no such page. */
export const questionsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId/questions',
  remountDeps: ({ params }) => params.assignmentId,
  beforeLoad: async ({ context, params }) => {
    // Graders read the key on Answers & rubric.
    const auth = await context.queryClient.ensureQueryData(authQuery);
    if (!isInstructor(auth))
      throw redirect({
        to: '/assignments/$assignmentId',
        params,
        replace: true,
      });
  },
  loader: async ({ context, params }) => {
    const data = await loadAnswerKey(context.queryClient, params.assignmentId);
    if (data.outline.versions_with_own_pdf.length)
      throw redirect({
        to: '/assignments/$assignmentId',
        params,
        replace: true,
      });
    return data;
  },
  component: lazyRouteComponent(() => import('./routes/questions-page')),
  pendingComponent: AssignmentLoading,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

export const outlineRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId/outline',
  validateSearch: (
    search: Record<string, unknown>
  ): { version?: string; areas?: 'choose' } => ({
    version:
      typeof search.version === 'string' && search.version
        ? search.version
        : undefined,
    areas: search.areas === 'choose' ? 'choose' : undefined,
  }),
  loaderDeps: ({ search }) => ({ version: search.version }),
  remountDeps: ({ params }) => params.assignmentId,
  loader: async ({ context, params: { assignmentId }, deps }) => {
    const assignment = await requireAssignment(
      context.queryClient,
      assignmentId
    );
    const outline = await context.queryClient.fetchQuery({
      ...outlineQuery(assignmentId, deps.version),
      staleTime: 0,
    });
    return { assignment, outline };
  },
  component: lazyRouteComponent(() => import('./routes/outline-page')),
  pendingComponent: AssignmentLoading,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

export const submissionsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId/submissions',
  // `?show=attention` opens on the papers that need a person,
  // for links about papers that are not matched to the roster.
  validateSearch: (
    search: Record<string, unknown>
  ): { show?: 'attention' } => ({
    show: search.show === 'attention' ? 'attention' : undefined,
  }),
  remountDeps: ({ params }) => params.assignmentId,
  loader: async ({ context, params: { assignmentId } }) => {
    const assignment = await requireAssignment(
      context.queryClient,
      assignmentId
    );
    const [submissions, students] = await Promise.all([
      context.queryClient.fetchQuery({
        ...submissionsQuery(assignmentId),
        staleTime: 0,
      }),
      loadRoster(context.queryClient),
    ]);
    return { assignment, submissions, students };
  },
  component: lazyRouteComponent(() => import('./routes/submissions-page')),
  pendingComponent: AssignmentLoading,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

export const reviewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId/review',
  remountDeps: ({ params }) => params.assignmentId,
  loader: async ({ context, params: { assignmentId } }) => {
    const assignment = await requireAssignment(
      context.queryClient,
      assignmentId
    );
    const [submissions, qa, students] = await Promise.all([
      context.queryClient.fetchQuery({
        ...submissionsQuery(assignmentId),
        staleTime: 0,
      }),
      context.queryClient.fetchQuery({
        ...assignmentQAQuery(assignmentId),
        staleTime: 0,
      }),
      loadRoster(context.queryClient),
    ]);
    return { assignment, submissions, qa, students };
  },
  component: lazyRouteComponent(() => import('./routes/review-page')),
  pendingComponent: AssignmentLoading,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

export const reviewSubmissionRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId/review/$submissionId',
  remountDeps: ({ params }) => params.assignmentId,
  loader: async ({ context, params: { assignmentId, submissionId } }) => {
    const assignment = await requireAssignment(
      context.queryClient,
      assignmentId
    );
    const id = Number(submissionId);
    if (!Number.isInteger(id)) throw notFound();
    const [submissions, qa, answers] = await Promise.all([
      context.queryClient.fetchQuery({
        ...submissionsQuery(assignmentId),
        staleTime: 0,
      }),
      context.queryClient.fetchQuery({
        ...assignmentQAQuery(assignmentId),
        staleTime: 0,
      }),
      context.queryClient.fetchQuery({
        ...submissionAnswersQuery(assignmentId, id),
        staleTime: 0,
      }),
    ]);
    if (!submissions.some((submission) => submission.id === id))
      throw notFound();
    return { assignment, submissions, qa, answers, submissionId: id };
  },
  component: lazyRouteComponent(
    () => import('./routes/review-submission-page')
  ),
  pendingComponent: AssignmentLoading,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

export const statisticsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId/statistics',
  remountDeps: ({ params }) => params.assignmentId,
  loader: async ({ context, params: { assignmentId } }) => {
    const assignment = await requireAssignment(
      context.queryClient,
      assignmentId
    );
    const statistics = await context.queryClient.fetchQuery({
      ...assignmentStatisticsQuery(assignmentId),
      staleTime: 0,
    });
    return { assignment, statistics };
  },
  component: lazyRouteComponent(
    () => import('./routes/assignment-statistics-page')
  ),
  pendingComponent: AssignmentLoading,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

export const assistantRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/assignments/$assignmentId/assistant',
  remountDeps: ({ params }) => params.assignmentId,
  beforeLoad: async ({ context }) => {
    // The workspace's owner gives its work to an assistant.
    const auth = await context.queryClient.ensureQueryData(authQuery);
    if (!isInstructor(auth)) throw notFound();
  },
  loader: async ({ context, params: { assignmentId } }) => {
    const assignment = await requireAssignment(
      context.queryClient,
      assignmentId
    );
    const overview = await context.queryClient.fetchQuery({
      ...assistantQuery(assignmentId),
      staleTime: 0,
    });
    return { assignment, overview };
  },
  component: lazyRouteComponent(() => import('./routes/assistant-page')),
  pendingComponent: AssignmentLoading,
  errorComponent: RouteError,
  notFoundComponent: RouteNotFound,
});

export const peopleRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/people',
  beforeLoad: async ({ context }) => {
    const auth = await context.queryClient.ensureQueryData(authQuery);
    if (!workspaceBase || !isInstructor(auth)) throw notFound();
    return { staffAccess: auth.enabled };
  },
  loader: async ({ context }) => {
    const [students, staff] = await Promise.all([
      context.queryClient.fetchQuery({ ...rosterQuery, staleTime: 0 }),
      context.staffAccess
        ? context.queryClient.fetchQuery({ ...staffQuery, staleTime: 0 })
        : null,
    ]);
    return { students, staff };
  },
  pendingComponent: PeopleLoading,
  component: lazyRouteComponent(() => import('./routes/people-page')),
  errorComponent: RouteError,
});

export const courseSettingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/settings',
  beforeLoad: async ({ context }) => {
    const auth = await context.queryClient.ensureQueryData(authQuery);
    if (!isInstructor(auth)) throw notFound();
  },
  loader: ({ context }) =>
    context.queryClient.fetchQuery({ ...workspaceQuery, staleTime: 0 }),
  component: lazyRouteComponent(() => import('./routes/course-settings-page')),
  errorComponent: RouteError,
});

export const newAssignmentStyleRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/settings/styles/new',
  beforeLoad: async ({ context }) => {
    const auth = await context.queryClient.ensureQueryData(authQuery);
    if (!isInstructor(auth)) throw notFound();
  },
  component: lazyRouteComponent(
    () => import('./routes/assignment-style-page'),
    'NewAssignmentStylePage'
  ),
  errorComponent: RouteError,
});

export const editAssignmentStyleRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/settings/styles/$styleId',
  beforeLoad: async ({ context }) => {
    const auth = await context.queryClient.ensureQueryData(authQuery);
    if (!isInstructor(auth)) throw notFound();
  },
  component: lazyRouteComponent(
    () => import('./routes/assignment-style-page'),
    'EditAssignmentStylePage'
  ),
  errorComponent: RouteError,
});

export const setupRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/setup',
  beforeLoad: async ({ context }) => {
    const auth = await context.queryClient.ensureQueryData(authQuery);
    if (!isInstructor(auth)) throw notFound();
  },
  component: lazyRouteComponent(() => import('./routes/setup-page')),
  errorComponent: RouteError,
});

// Needs no course. The server decides who may see the checks, and the page
// shows its refusal.
export const computerRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/computer',
  component: lazyRouteComponent(() => import('./routes/computer-page')),
  errorComponent: RouteError,
});

// Open to everyone who can open the app; the page hides what a visitor may not see.
export const helpRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/help',
  component: lazyRouteComponent(() => import('./routes/help-page')),
  errorComponent: RouteError,
});

export function createAppRouter(queryClient: QueryClient) {
  return createRouter({
    basepath: workspaceBase || '/',
    routeTree: rootRoute.addChildren([
      indexRoute,
      coursesRoute,
      assignmentsRoute,
      newAssignmentRoute,
      gradeRoute,
      scansRoute,
      overviewRoute,
      questionsRoute,
      outlineRoute,
      submissionsRoute,
      reviewRoute,
      reviewSubmissionRoute,
      statisticsRoute,
      assistantRoute,
      peopleRoute,
      courseSettingsRoute,
      newAssignmentStyleRoute,
      editAssignmentStyleRoute,
      setupRoute,
      computerRoute,
      helpRoute,
    ]),
    context: { queryClient },
    // Fuzzy mode runs the parent assignment route's loader, and Workspace renders that page.
    notFoundMode: 'root',
    defaultPreload: 'intent',
    defaultPreloadStaleTime: 0,
    defaultPendingMs: 200,
    defaultPendingMinMs: 200,
    scrollRestoration: true,
    // Search params select within a page, so they share its scroll position.
    getScrollRestorationKey: (location) => location.pathname,
  });
}

declare module '@tanstack/react-router' {
  interface Register {
    router: ReturnType<typeof createAppRouter>;
  }
}
