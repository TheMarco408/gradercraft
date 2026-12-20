// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { serverClient } from '@/api/client';
import { InviteDialog } from './invite-link';

let root: Root;
let container: HTMLDivElement;
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(() => {
  act(() => root.unmount());
  document.body.innerHTML = '';
  vi.restoreAllMocks();
});

const button = (name: string) =>
  [...document.querySelectorAll('button')].find((item) =>
    item.textContent?.startsWith(name)
  );

const show = (canInvite: boolean) =>
  act(async () =>
    root.render(
      <InviteDialog
        email="ta@school.edu"
        open
        canInvite={canInvite}
        onClose={() => {}}
      />
    )
  );

function answer(address: string | null) {
  return vi.spyOn(serverClient, 'POST').mockResolvedValue({
    data: {
      email: 'ta@school.edu',
      path: '/auth/invite#abc',
      expires_at: '2026-12-26T00:00:00Z',
      address,
    },
  } as never);
}

const link = () =>
  (document.querySelector('[aria-label="Invite link"]') as HTMLInputElement)
    .value;

it('makes a link only when asked, at the address set for this server', async () => {
  const post = answer('https://grading.school.edu');
  await show(true);
  expect(post).not.toHaveBeenCalled();
  await act(async () => button('Make invite link')!.click());
  expect(post).toHaveBeenCalledWith('/api/invites', {
    body: { email: 'ta@school.edu' },
  });
  expect(link()).toBe('https://grading.school.edu/auth/invite#abc');
  expect(document.querySelector('[role="note"]')).toBeNull();
});

it('says when the link opens on this computer only', async () => {
  vi.stubGlobal('location', new URL('http://127.0.0.1:8100/people'));
  answer(null);
  await show(true);
  await act(async () => button('Make invite link')!.click());
  expect(link()).toBe('http://127.0.0.1:8100/auth/invite#abc');
  expect(document.querySelector('[role="note"]')?.textContent).toContain(
    'only on this computer'
  );
});

it('sends an instructor who is no admin to the person who can', async () => {
  await show(false);
  expect(button('Make invite link')).toBeUndefined();
  expect(document.body.textContent).toContain(
    'ask the person who runs this GraderCraft'
  );
});
