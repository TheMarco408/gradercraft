/**
 * The start-up page: what GraderCraft opens on, outside any course. It leads
 * to the courses, plays the four steps, and shows a tip and what is new.
 * Course settings can skip it (see the index route in `router.tsx`).
 */
import { Link } from '@tanstack/react-router';
import { useQuery } from '@tanstack/react-query';
import { ArrowRight } from 'lucide-react';
import { authQuery, admitted } from '@/api/auth';
import { computerQuery } from '@/api/help';
import { ComputerLink } from '@/components/computer-link';
import { GithubLink } from '@/components/github-link';
import { HowItWorks } from '@/components/how-it-works';
import { ModeToggle } from '@/components/mode-toggle';
import { TipCard, WhatsNewCard } from '@/components/start-page-cards';
import { buttonVariants } from '@/components/ui/button';

/** The page's one main action, larger than the buttons elsewhere. */
const startButton = buttonVariants({ size: 'lg', className: 'h-11 px-5' });

/** The whole page. The version is left out until the server has told it. */
export default function HomePage() {
  const auth = useQuery(authQuery).data;
  const signedOut = Boolean(auth && !admitted(auth));
  // The server tells its version only to someone who may use it.
  const version = useQuery({
    ...computerQuery,
    enabled: Boolean(auth) && !signedOut,
  }).data?.app_version;
  return (
    <div className="mx-auto flex min-h-[calc(100svh-6rem)] w-full max-w-6xl flex-col justify-center gap-5">
      <header className="flex flex-wrap items-center gap-x-5 gap-y-4">
        <img src="/favicon.svg" alt="" className="size-16 shrink-0" />
        <div className="min-w-0 flex-1 basis-72">
          <h1 className="flex flex-wrap items-center gap-x-3 gap-y-1 text-3xl leading-9 font-semibold tracking-tight">
            GraderCraft
            {version && (
              <span className="rounded-full border bg-card px-2.5 py-0.5 text-xs leading-5 font-medium tracking-normal text-muted-foreground">
                Version {version}
              </span>
            )}
          </h1>
          <p className="mt-1 text-base text-muted-foreground">
            Grade paper assignments from a stack of scans, with no friction.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <GithubLink />
          {!signedOut && <ComputerLink />}
          <ModeToggle />
          {signedOut ? (
            <a href="/auth/login" className={startButton}>
              Sign in with Google
            </a>
          ) : (
            <Link to="/courses" className={startButton}>
              Start grading
              <ArrowRight aria-hidden="true" />
            </Link>
          )}
        </div>
      </header>
      <HowItWorks className="rounded-xl border bg-card p-5 lg:p-6" />
      <div className="grid gap-5 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <TipCard />
        <WhatsNewCard version={version} />
      </div>
    </div>
  );
}
