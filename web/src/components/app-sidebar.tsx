/**
 * The sidebar: the course's pages, the open assignment's pages, Help, and the
 * buttons that belong to the whole app.
 */
import { workspaceBase } from '@/api/client';
import { useContext } from 'react';
import { WorkspacePages } from '@/lib/workspace-pages';
import { Link, useMatchRoute, useRouterState } from '@tanstack/react-router';
import { useQuery } from '@tanstack/react-query';
import {
  BookOpen,
  Bot,
  ChartColumn,
  ClipboardCheck,
  FileText,
  Files,
  House,
  LifeBuoy,
  ListChecks,
  PenLine,
  Settings,
  Wrench,
  SquareDashedMousePointer,
  Users,
} from 'lucide-react';
import { authQuery, isInstructor } from '@/api/auth';
import { outlineQuery } from '@/api/outline';
import { useAssignmentNavigation } from '@/hooks/use-assignment-navigation';
import { QuitButton } from './quit-button';
import { ComputerLink } from './computer-link';
import { GithubLink } from './github-link';
import { ModeToggle } from './mode-toggle';
import { AuthControl } from './auth-control';
import { ScansIcon } from './scans-icon';
import { buttonVariants } from './ui/button';
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarResizeHandle,
  SidebarSeparator,
  useSidebar,
  SidebarTrigger,
} from './ui/sidebar';

const menuButtonClass =
  'min-h-11 px-4 text-sm transition-none group-data-[collapsible=icon]:h-11! group-data-[collapsible=icon]:w-12! group-data-[collapsible=icon]:px-4! focus-visible:ring-2 focus-visible:ring-inset';

/** The icons at the bottom: each fills its column of the row they share. */
const footerIconClass = 'h-11 w-full border-0 hover:bg-sidebar-accent';

export function AppSidebar() {
  const { assignment: routeAssignment } = useAssignmentNavigation();
  const assignment = routeAssignment;
  const matchRoute = useMatchRoute();
  // While a page loads, its link lights up at once; otherwise the page shown.
  // (`pending: navigating` alone matched only mid-navigation.)
  const navigating = useRouterState({
    select: (state) => state.status === 'pending',
  });
  const pages = useContext(WorkspacePages);
  const gradingPage = pages.find(
    (page) =>
      page.path === '/assignments/$assignmentId/grade' &&
      page.data.assignment.id === assignment?.id
  );
  const gradingSelection =
    gradingPage?.path === '/assignments/$assignmentId/grade'
      ? {
          submission: gradingPage.data.submission?.id,
          question: gradingPage.data.question?.id,
        }
      : {};
  const { setOpenMobile, isMobile, open, openMobile } = useSidebar();
  const browsing =
    (Boolean(workspaceBase) &&
      Boolean(matchRoute({ to: '/', pending: navigating }))) ||
    Boolean(matchRoute({ to: '/assignments', pending: navigating })) ||
    Boolean(matchRoute({ to: '/assignments/new', pending: navigating }));
  const auth = useQuery(authQuery);
  const instructor = Boolean(workspaceBase) && isInstructor(auth.data);
  const managesPeople = instructor;
  const onPeople = Boolean(matchRoute({ to: '/people', pending: navigating }));
  const onSettings = Boolean(
    matchRoute({ to: '/settings', pending: navigating })
  );
  const onSetup = Boolean(matchRoute({ to: '/setup', pending: navigating }));
  const onHelp = Boolean(matchRoute({ to: '/help', pending: navigating }));
  const onCourses = Boolean(
    matchRoute({ to: '/courses', pending: navigating })
  );
  const expanded = isMobile ? openMobile : open;
  const courseLinks = Boolean(workspaceBase);
  const showPeople = courseLinks && managesPeople;
  const close = () => setOpenMobile(false);
  // A paper printed from the teacher's own PDF has no Questions page. The last
  // answer is kept while a save refreshes it, so the link does not blink.
  const ownPdf = useQuery({
    ...outlineQuery(assignment?.id ?? ''),
    enabled: instructor && !!assignment,
    placeholderData: (previous, query) =>
      query?.queryKey[1] === assignment?.id ? previous : undefined,
  }).data?.versions_with_own_pdf;
  const hasQuestions = instructor && ownPdf?.length === 0;
  const destinations = (
    [
      {
        to: '/assignments/$assignmentId/outline',
        title: 'Outline',
        icon: SquareDashedMousePointer,
      },
      {
        to: '/assignments/$assignmentId/questions',
        title: 'Questions',
        icon: ListChecks,
      },
      {
        to: '/assignments/$assignmentId',
        title: 'Answers & rubric',
        icon: BookOpen,
      },
      {
        to: '/assignments/$assignmentId/scans',
        title: 'Scans',
        icon: ScansIcon,
      },
      {
        to: '/assignments/$assignmentId/submissions',
        title: 'Submissions',
        icon: Files,
      },
      {
        to: '/assignments/$assignmentId/grade',
        title: 'Grade',
        icon: PenLine,
      },
      {
        to: '/assignments/$assignmentId/review',
        title: 'Review grades',
        icon: ClipboardCheck,
      },
      {
        to: '/assignments/$assignmentId/statistics',
        title: 'Statistics',
        icon: ChartColumn,
      },
      {
        to: '/assignments/$assignmentId/assistant',
        title: 'AI assistant',
        icon: Bot,
      },
    ] as const
  ).filter(
    (destination) =>
      // The owner's page: a grader who joined grades, and is not shown it.
      (destination.title !== 'AI assistant' || managesPeople) &&
      (destination.title !== 'Questions' || hasQuestions)
  );
  return (
    <>
      <Sidebar
        id="assignment-sidebar"
        collapsible="icon"
        aria-label="Navigation"
      >
        <SidebarHeader className="h-14 shrink-0 flex-row items-center gap-0 overflow-hidden border-b border-sidebar-border px-2">
          <SidebarTrigger
            className="h-11 w-12 shrink-0 active:translate-y-0!"
            aria-expanded={expanded}
          />
          {/* A plain link, not a router one: the course list lies outside the
              open course's part of the app, so the page has to load again. */}
          <a
            href="/courses"
            title="All courses"
            aria-label="GraderCraft: all courses"
            className="-ms-2 flex h-11 min-w-0 items-center rounded-sm text-sm font-medium underline-offset-4 outline-none group-data-[collapsible=icon]:hidden hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
          >
            <span className="truncate">GraderCraft</span>
          </a>
        </SidebarHeader>
        <SidebarContent className="overflow-x-hidden pt-2">
          {(courseLinks || showPeople) && (
            <nav aria-label="Course" className="w-full">
              <SidebarGroup className="px-2 py-0">
                <SidebarMenu>
                  {courseLinks && (
                    <SidebarMenuItem>
                      <SidebarMenuButton
                        className={menuButtonClass}
                        tooltip="Assignments"
                        aria-label="Assignments"
                        isActive={browsing}
                        render={<Link to="/assignments" onClick={close} />}
                        aria-current={browsing ? 'page' : undefined}
                      >
                        <FileText aria-hidden="true" />
                        <span className="group-data-[collapsible=icon]:hidden">
                          Assignments
                        </span>
                      </SidebarMenuButton>
                    </SidebarMenuItem>
                  )}
                  {showPeople && (
                    <SidebarMenuItem>
                      <SidebarMenuButton
                        className={menuButtonClass}
                        tooltip="People"
                        aria-label="People"
                        isActive={onPeople}
                        render={<Link to="/people" onClick={close} />}
                        aria-current={onPeople ? 'page' : undefined}
                      >
                        <Users aria-hidden="true" />
                        <span className="group-data-[collapsible=icon]:hidden">
                          People
                        </span>
                      </SidebarMenuButton>
                    </SidebarMenuItem>
                  )}
                  {courseLinks && instructor && (
                    <SidebarMenuItem>
                      <SidebarMenuButton
                        className={menuButtonClass}
                        tooltip="Settings"
                        aria-label="Settings"
                        isActive={onSettings}
                        render={<Link to="/settings" onClick={close} />}
                        aria-current={onSettings ? 'page' : undefined}
                      >
                        <Settings aria-hidden="true" />
                        <span className="group-data-[collapsible=icon]:hidden">
                          Settings
                        </span>
                      </SidebarMenuButton>
                    </SidebarMenuItem>
                  )}
                  {courseLinks && instructor && (
                    <SidebarMenuItem>
                      <SidebarMenuButton
                        className={menuButtonClass}
                        tooltip="Setup"
                        aria-label="Setup"
                        isActive={onSetup}
                        render={<Link to="/setup" onClick={close} />}
                        aria-current={onSetup ? 'page' : undefined}
                      >
                        <Wrench aria-hidden="true" />
                        <span className="group-data-[collapsible=icon]:hidden">
                          Setup
                        </span>
                      </SidebarMenuButton>
                    </SidebarMenuItem>
                  )}
                </SidebarMenu>
              </SidebarGroup>
            </nav>
          )}
          {assignment && (
            <nav aria-label={assignment.title} className="w-full">
              <SidebarGroup className="px-2 py-0">
                {(courseLinks || showPeople) && (
                  <SidebarSeparator className="mx-4 my-2 group-data-[collapsible=icon]:mx-2" />
                )}
                <SidebarGroupContent>
                  <SidebarMenu>
                    {destinations.map(({ to, title, icon: Icon }) => {
                      const active = Boolean(
                        matchRoute({
                          to,
                          pending: navigating,
                          fuzzy: to === '/assignments/$assignmentId/review',
                        })
                      );
                      return (
                        <SidebarMenuItem key={to}>
                          <SidebarMenuButton
                            className={menuButtonClass}
                            tooltip={title}
                            aria-label={title}
                            isActive={active}
                            render={
                              <Link
                                to={to}
                                params={{ assignmentId: assignment.id }}
                                search={
                                  to === '/assignments/$assignmentId/grade'
                                    ? gradingSelection
                                    : {}
                                }
                                onClick={close}
                              />
                            }
                            aria-current={active ? 'page' : undefined}
                          >
                            <Icon aria-hidden="true" />
                            <span className="group-data-[collapsible=icon]:hidden">
                              {title}
                            </span>
                          </SidebarMenuButton>
                        </SidebarMenuItem>
                      );
                    })}
                  </SidebarMenu>
                </SidebarGroupContent>
              </SidebarGroup>
            </nav>
          )}
          <nav aria-label="Help" className="mt-auto w-full">
            <SidebarGroup className="px-2 py-2">
              <SidebarMenu>
                <SidebarMenuItem>
                  <SidebarMenuButton
                    className={menuButtonClass}
                    tooltip="Help (?)"
                    aria-label="Help"
                    aria-keyshortcuts="Shift+?"
                    isActive={onHelp}
                    render={<Link to="/help" onClick={close} />}
                    aria-current={onHelp ? 'page' : undefined}
                  >
                    <LifeBuoy aria-hidden="true" />
                    <span className="group-data-[collapsible=icon]:hidden">
                      Help
                    </span>
                  </SidebarMenuButton>
                </SidebarMenuItem>
              </SidebarMenu>
            </SidebarGroup>
          </nav>
        </SidebarContent>
        <SidebarFooter className="gap-1 border-t border-sidebar-border px-2 py-2">
          {/* The account has a row of its own, so its name stays readable. */}
          <div className="min-w-0 empty:hidden">
            <AuthControl variant="sidebar" compact={!expanded} />
          </div>
          {/* The icons are 3rem wide and shrink together when the sidebar is
              too narrow for all of them; collapsed, they stand in a column. */}
          <div className="grid auto-cols-[minmax(0,3rem)] grid-flow-col justify-end gap-1 group-data-[collapsible=icon]:grid-flow-row group-data-[collapsible=icon]:justify-start">
            {/* A plain link, for the same reason as the title above. */}
            <a
              href="/courses"
              title="Home: all courses"
              aria-label="Home: all courses"
              aria-current={onCourses ? 'page' : undefined}
              className={buttonVariants({
                variant: 'ghost',
                size: 'icon',
                className: `${footerIconClass} aria-[current=page]:bg-sidebar-accent`,
              })}
            >
              <House aria-hidden="true" />
            </a>
            <GithubLink className={footerIconClass} />
            <ComputerLink
              onClick={close}
              className={`${footerIconClass} aria-[current=page]:bg-sidebar-accent`}
            />
            <ModeToggle
              side={expanded ? 'top' : 'right'}
              align="end"
              className={`${footerIconClass} aria-expanded:bg-sidebar-accent`}
            />
            <QuitButton className={footerIconClass} />
          </div>
        </SidebarFooter>
        <SidebarResizeHandle />
      </Sidebar>
    </>
  );
}
