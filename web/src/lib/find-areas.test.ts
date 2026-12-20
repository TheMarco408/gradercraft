import { QueryClient } from '@tanstack/react-query';
import { describe, expect, it, vi } from 'vitest';
import type { AssignmentOutline } from '@/api/outline';
import { areasAfterTemplate } from './find-areas';

vi.mock('@/api/outline', () => ({ findAnswerAreas: vi.fn() }));
vi.mock('@/api/course-checks', () => ({
  courseChecksQuery: {
    queryKey: ['course-checks'],
    queryFn: async () => ({ answer_areas: 'find' }),
  },
}));

function outline(fields: Partial<AssignmentOutline>) {
  return {
    can_find_areas: true,
    area_check: null,
    ...fields,
  } as AssignmentOutline;
}

describe('areasAfterTemplate', () => {
  it('follows the course choice for a teacher’s own template', async () => {
    expect(await areasAfterTemplate(new QueryClient(), outline({}))).toBe(
      'find'
    );
  });

  it('asks nothing when the server is already reading printed labels', async () => {
    const finding = outline({
      area_check: { status: 'finding', reasons: [], error: null },
    });
    expect(await areasAfterTemplate(new QueryClient(), finding)).toBe('none');
  });

  it('does nothing when areas cannot be found', async () => {
    expect(
      await areasAfterTemplate(
        new QueryClient(),
        outline({ can_find_areas: false })
      )
    ).toBe('none');
  });
});
