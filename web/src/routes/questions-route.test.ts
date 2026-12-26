// @vitest-environment happy-dom
/** Tests who gets the Questions page, and for which assignments. */
import { expect, it, vi } from 'vitest';
import { questionsRoute } from '@/router';

const params = { assignmentId: 'a1' };

/** A query client that answers every question about the assignment. */
const client = (role: string, ownPdf: string[] = []) => ({
  getQueryData: () => [{ id: 'a1', title: 'Quiz' }],
  ensureQueryData: vi.fn(async () => ({ enabled: true, role })),
  fetchQuery: vi.fn(async () => ({ versions_with_own_pdf: ownPdf })),
});
const call = (step: 'beforeLoad' | 'loader', queryClient: unknown) =>
  (questionsRoute.options[step] as (input: unknown) => Promise<unknown>)({
    context: { queryClient },
    params,
  });
const toAnswers = {
  options: { to: '/assignments/$assignmentId', params, replace: true },
};

it('sends a grader to the page where the key is read', async () => {
  await expect(call('beforeLoad', client('grader'))).rejects.toMatchObject(
    toAnswers
  );
  await expect(
    call('beforeLoad', client('instructor'))
  ).resolves.toBeUndefined();
});

it('sends an assignment with an uploaded PDF to Answers & rubric', async () => {
  // Also when only one of its versions was uploaded.
  await expect(
    call('loader', client('instructor', ['B']))
  ).rejects.toMatchObject(toAnswers);
  await expect(call('loader', client('instructor'))).resolves.toMatchObject({
    assignment: { id: 'a1' },
  });
});
