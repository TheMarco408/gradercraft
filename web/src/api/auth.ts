import { queryOptions } from '@tanstack/react-query';
import { client, readData, serverClient } from './client';
import type { components } from './schema';

export type AuthStatus = components['schemas']['AuthStatus'];

export const authQuery = queryOptions({
  queryKey: ['auth'],
  queryFn: async ({ signal }) =>
    readData(await client.GET('/auth/me', { signal })),
});

export async function logout() {
  await client.POST('/auth/logout');
}

export function admitted(auth: AuthStatus) {
  return !auth.enabled || auth.admin || Boolean(auth.user);
}

/** Instructor pages: open to instructors, and to everyone when sign-in is off (one person on their own computer). */
export function isInstructor(auth: AuthStatus | undefined) {
  return Boolean(auth && (!auth.enabled || auth.role === 'instructor'));
}

/** Sign in with a local account; resolves to the page to open next. */
export async function signIn(email: string, password: string, next?: string) {
  return readData(
    await serverClient.POST('/auth/login', {
      body: { email, password, next: next ?? null },
    })
  );
}

/** Set a password with an invite link's token, which signs in too. */
export async function acceptInvite(token: string, password: string) {
  return readData(
    await serverClient.POST('/auth/invite', { body: { token, password } })
  );
}
