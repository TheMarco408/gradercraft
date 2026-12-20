// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { authQuery, type AuthStatus } from '@/api/auth';
import { AuthControl } from './auth-control';

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

async function show(status: AuthStatus) {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity } },
  });
  client.setQueryData(authQuery.queryKey, status);
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <AuthControl variant="sidebar" />
      </QueryClientProvider>
    )
  );
}

it('offers the owner at the server’s computer no sign-in', async () => {
  await show({ enabled: true, user: null, admin: true, role: 'instructor' });
  expect(container.textContent).toBe('');
});

it('offers sign-in to a visitor who is not signed in', async () => {
  await show({ enabled: true, user: null, admin: false, role: null });
  expect(container.textContent).toContain('Sign in');
});

it('shows a signed-in admin their account', async () => {
  const email = 'boss@school.edu';
  await show({
    enabled: true,
    user: { id: email, email, name: email },
    admin: true,
    role: 'instructor',
  });
  expect(container.textContent).toContain(email);
});
