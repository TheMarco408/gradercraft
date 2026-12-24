// @vitest-environment happy-dom
import { QueryClient } from '@tanstack/react-query';
import { expect, it } from 'vitest';
import { createAppRouter } from '@/router';
import { helpTopics, searchTopics } from './help-topics';

it('sends every topic to a page the app has', () => {
  const paths = new Set(
    Object.keys(createAppRouter(new QueryClient()).routesByPath)
  );
  for (const topic of helpTopics) {
    const { destination } = topic;
    const path =
      'course' in destination
        ? destination.course
        : 'assignment' in destination
          ? destination.assignment
          : 'courses' in destination
            ? '/courses'
            : 'computer' in destination
              ? '/computer'
              : null;
    if (path) expect(paths, `${topic.id} → ${path}`).toContain(path);
  }
});

it('gives every topic its own id', () => {
  const ids = helpTopics.map((topic) => topic.id);
  expect(new Set(ids).size).toBe(ids.length);
});

it('finds a feature by its name or a word people use for it', () => {
  const ids = (query: string) =>
    searchTopics(helpTopics, query).map((topic) => topic.id);
  expect(ids('canvas')).toEqual(['canvas-import', 'canvas-export']);
  expect(ids('roster')).toContain('students');
  expect(ids('ocr')).toEqual(['read-answers']);
  expect(ids('  DELETE  course ')).toContain('delete-course');
  expect(ids('free space')).toEqual(
    expect.arrayContaining(['delete-course', 'course-copy'])
  );
  expect(ids('')).toHaveLength(helpTopics.length);
  expect(ids('zzzz')).toEqual([]);
});
