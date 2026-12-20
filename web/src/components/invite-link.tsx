import { useState } from 'react';
import { createInvite, isLocalLink } from '@/api/invites';
import { errorMessage } from '@/lib/error-message';
import { ErrorAlert } from './error-alert';
import { SteadyLabel } from './steady-label';
import { Button } from './ui/button';
import { Input } from './ui/input';
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from './ui/alert-dialog';

function InviteBody({
  email,
  canInvite,
}: {
  email: string;
  canInvite: boolean;
}) {
  const [invite, setInvite] = useState<Awaited<
    ReturnType<typeof createInvite>
  > | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState('');
  const [error, setError] = useState('');

  async function make() {
    if (busy) return;
    setBusy(true);
    setError('');
    setCopied('');
    try {
      setInvite(await createInvite(email));
    } catch (cause) {
      setError(errorMessage(cause, 'Could not make a link. Try again.'));
    } finally {
      setBusy(false);
    }
  }

  async function copy(link: string) {
    try {
      await navigator.clipboard.writeText(link);
      setCopied('Copied.');
    } catch {
      setCopied('Could not copy. Select the link and copy it.');
    }
  }

  return (
    <>
      <AlertDialogHeader>
        <AlertDialogTitle className="wrap-anywhere">
          Invite {email}
        </AlertDialogTitle>
        <AlertDialogDescription>
          {canInvite
            ? 'They need a password to sign in. Make a link and send it to them: it works once, and they choose their password with it. Someone who already signs in to GraderCraft needs no link.'
            : 'Someone who already signs in to GraderCraft can open this course now. Anyone else needs an invite link: ask the person who runs this GraderCraft to make one on this page.'}
        </AlertDialogDescription>
      </AlertDialogHeader>
      {invite && (
        <div className="grid gap-2 text-sm">
          <div className="flex gap-2">
            <Input
              readOnly
              aria-label="Invite link"
              value={invite.link}
              onFocus={(event) => event.target.select()}
            />
            <Button type="button" onClick={() => void copy(invite.link)}>
              Copy
            </Button>
          </div>
          <p role="status" className="text-muted-foreground">
            {copied ||
              `Works until ${new Date(invite.expiresAt).toLocaleString()}. It is shown only now; anyone who has it can set this person's password.`}
          </p>
          {isLocalLink(invite.link) && (
            <p role="note">
              This link opens only on this computer. Graders on other computers
              cannot connect to this GraderCraft yet, unless someone has set up
              an address for it.
            </p>
          )}
        </div>
      )}
      {error && <ErrorAlert error={error} />}
      <AlertDialogFooter>
        <AlertDialogCancel disabled={busy}>
          {invite || !canInvite ? 'Done' : 'Not now'}
        </AlertDialogCancel>
        {canInvite && !invite && (
          <Button type="button" disabled={busy} onClick={() => void make()}>
            <SteadyLabel
              busy={busy}
              idle="Make invite link"
              working="Making…"
            />
          </Button>
        )}
      </AlertDialogFooter>
    </>
  );
}

/** A one-time link for someone on the staff to set their password with. */
export function InviteDialog({
  email,
  open,
  canInvite,
  onClose,
}: {
  email: string;
  open: boolean;
  /** Only the owner and admins make links. */
  canInvite: boolean;
  onClose: () => void;
}) {
  return (
    <AlertDialog open={open} onOpenChange={(next) => !next && onClose()}>
      <AlertDialogContent>
        <InviteBody key={email} email={email} canInvite={canInvite} />
      </AlertDialogContent>
    </AlertDialog>
  );
}
