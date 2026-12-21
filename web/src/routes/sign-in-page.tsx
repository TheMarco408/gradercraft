/**
 * The sign-in page, and the page someone at this computer gets without the
 * owner cookie. GraderCraft's owner gets in through the desktop app or the
 * one-time link `gradercraft serve` prints, never with a password; invited
 * people sign in here with their email and password.
 */
import { useEffect, useState, type FormEvent } from 'react';
import { acceptInvite, authStatus, isOwnerHere, signIn } from '@/api/auth';
import { errorMessage } from '@/lib/error-message';
import { safeNext } from '@/lib/safe-next';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

/** The shortest password the server accepts (`accounts::MIN_PASSWORD_CHARS`). */
const MIN_PASSWORD_CHARS = 10;

/** The invite token: after `#`, so the browser never sends it anywhere. It is
 * taken out of the address bar at once, so it stays out of the history. */
function takeInviteToken() {
  const token = window.location.hash.replace(/^#/, '');
  if (token) window.history.replaceState(null, '', window.location.pathname);
  return token;
}

const inviteToken =
  window.location.pathname === '/auth/invite' ? takeInviteToken() : '';

/** How the owner gets in: the server says the same to the API. */
export const OPEN_FROM_THE_APP =
  'Open GraderCraft from its app, or use the link shown where you started it.';

/** Host names of this computer. At one of them, the visitor is at the
 * computer GraderCraft runs on, so the owner's way in is worth telling. This
 * only chooses what the page says; the server decides who gets in. */
const THIS_COMPUTER = ['localhost', '127.0.0.1', '[::1]'];

export default function SignInPage() {
  const invite = window.location.pathname === '/auth/invite';
  const next =
    new URLSearchParams(window.location.search).get('next') ?? undefined;
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [again, setAgain] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  // With sign-in off nobody can sign in here: only the owner's way in is left.
  const [signInOff, setSignInOff] = useState(false);
  const atThisComputer = THIS_COMPUTER.includes(window.location.hostname);
  // At this computer, the page first checks once whether this browser is the
  // owner after all, and says how to get in only when it is not.
  const [checking, setChecking] = useState(!invite && atThisComputer);

  useEffect(() => {
    if (invite) return;
    const stop = new AbortController();
    authStatus(stop.signal)
      .then((status) => setSignInOff(!status.enabled))
      .catch(() => {});
    return () => stop.abort();
  }, [invite]);

  useEffect(() => {
    if (invite || !atThisComputer) return;
    // Arriving from another website, the browser leaves out the owner
    // cookie (`SameSite=Strict`) on the way here, so the server sent this
    // page. A request this page makes itself is from the same site, so it
    // carries the cookie: when it shows this browser is the owner, the page
    // goes on to where it was meant to, with no reload by hand.
    const stop = new AbortController();
    isOwnerHere(stop.signal)
      .then((owner) => {
        if (owner) window.location.replace(safeNext(next));
        else setChecking(false);
      })
      .catch(() => setChecking(false));
    return () => stop.abort();
  }, [invite, atThisComputer, next]);

  if (checking) return <main className="min-h-svh" aria-busy="true" />;

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError('');
    if (invite && password !== again) {
      setError('The two passwords are not the same.');
      return;
    }
    setBusy(true);
    try {
      const done = invite
        ? await acceptInvite(inviteToken, password)
        : await signIn(email, password, next);
      // The server only ever returns a path on this server.
      window.location.assign(done.next);
    } catch (failure) {
      setError(errorMessage(failure, 'Could not sign in. Try again.'));
      setBusy(false);
    }
  }

  return (
    <main className="mx-auto flex min-h-svh w-full max-w-sm flex-col justify-center px-4 py-12 text-sm">
      <h1 className="mb-2 text-2xl font-semibold">
        {invite
          ? 'Set your password'
          : signInOff
            ? 'Open GraderCraft'
            : 'Sign in to GraderCraft'}
      </h1>
      {!invite && (atThisComputer || signInOff) && (
        <p className="mb-6">{OPEN_FROM_THE_APP}</p>
      )}
      {!signInOff && (
        <p className="mb-6 text-muted-foreground">
          {invite
            ? `Choose a password of at least ${MIN_PASSWORD_CHARS} characters. You will use it with your email address to sign in.`
            : 'Use the email address you were invited with.'}
        </p>
      )}
      {!invite && signInOff ? null : invite && !inviteToken ? (
        <p role="alert" className="text-destructive">
          This invite link is incomplete. Open the whole link you were sent.
        </p>
      ) : (
        <form className="grid gap-4" onSubmit={submit}>
          {!invite && (
            <div className="grid gap-2">
              <Label htmlFor="email" className="text-sm">
                Email
              </Label>
              <Input
                id="email"
                type="email"
                autoComplete="username"
                required
                value={email}
                onChange={(event) => setEmail(event.target.value)}
                className="h-11 text-sm md:text-sm"
              />
            </div>
          )}
          <div className="grid gap-2">
            <Label htmlFor="password" className="text-sm">
              {invite ? 'New password' : 'Password'}
            </Label>
            <Input
              id="password"
              type="password"
              autoComplete={invite ? 'new-password' : 'current-password'}
              required
              minLength={invite ? MIN_PASSWORD_CHARS : undefined}
              value={password}
              onChange={(event) => setPassword(event.target.value)}
              className="h-11 text-sm md:text-sm"
            />
          </div>
          {invite && (
            <div className="grid gap-2">
              <Label htmlFor="again" className="text-sm">
                New password again
              </Label>
              <Input
                id="again"
                type="password"
                autoComplete="new-password"
                required
                value={again}
                onChange={(event) => setAgain(event.target.value)}
                className="h-11 text-sm md:text-sm"
              />
            </div>
          )}
          {error && (
            <p role="alert" className="text-destructive">
              {error}
            </p>
          )}
          <Button type="submit" disabled={busy}>
            {busy
              ? invite
                ? 'Saving...'
                : 'Signing in...'
              : invite
                ? 'Set password and sign in'
                : 'Sign in'}
          </Button>
        </form>
      )}
    </main>
  );
}
