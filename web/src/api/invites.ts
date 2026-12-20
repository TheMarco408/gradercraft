import { readData, serverClient } from './client';

/**
 * Admins only: a link that lets `email` set a password, replacing any
 * earlier link for them. Its secret part is shown this once.
 */
export async function createInvite(email: string) {
  const invite = readData(
    await serverClient.POST('/api/invites', { body: { email } })
  );
  return {
    link: (invite.address ?? window.location.origin) + invite.path,
    expiresAt: invite.expires_at,
  };
}

/** Whether a link opens on this computer only. */
export function isLocalLink(link: string) {
  const { hostname } = new URL(link);
  return (
    hostname === 'localhost' ||
    hostname === '[::1]' ||
    hostname.endsWith('.localhost') ||
    hostname.startsWith('127.')
  );
}
