import { useState, type FormEvent } from 'react';
import { acceptInvite, signIn } from '@/api/auth';
import { errorMessage } from '@/lib/error-message';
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

export default function SignInPage() {
  const invite = window.location.pathname === '/auth/invite';
  const next =
    new URLSearchParams(window.location.search).get('next') ?? undefined;
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [again, setAgain] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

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
        {invite ? 'Set your password' : 'Sign in to GraderCraft'}
      </h1>
      <p className="mb-6 text-muted-foreground">
        {invite
          ? `Choose a password of at least ${MIN_PASSWORD_CHARS} characters. You will use it with your email address to sign in.`
          : 'Use the email address you were invited with.'}
      </p>
      {invite && !inviteToken ? (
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
