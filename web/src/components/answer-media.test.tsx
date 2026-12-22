// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { QuestionEdit } from '@/api/queries';
import { QuestionMediaEditor } from './question-media-editor';
import { QuestionCode, QuestionPictures } from './question-pictures';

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
});

const edit = (change: Partial<QuestionEdit> = {}): QuestionEdit => ({
  source_line: 1,
  prompt: 'Q',
  points: 2,
  answers: [],
  rubric: [],
  remove: false,
  from_parent: false,
  ...change,
});
const button = (name: string) =>
  [...container.querySelectorAll('button')].find(
    (item) => item.textContent?.trim() === name
  );

it('the answer editor labels and sets the answer fields, not the question ones', async () => {
  const onChange = vi.fn();
  await act(async () =>
    root.render(
      <QuestionMediaEditor
        answer
        edit={edit({ code: { text: 'question code', language: '' } })}
        disabled={false}
        onChange={onChange}
      />
    )
  );
  expect(container.textContent).toContain('Add answer picture');
  expect(container.textContent).toContain(
    "Graders see this; it isn't printed for students."
  );
  expect(container.textContent).not.toContain('question code');
  await act(async () => button('Add answer code')!.click());
  expect(onChange).toHaveBeenCalledWith({
    answer_code: { text: '', language: '' },
  });
});

it('shows existing answer code and removes it by emptying it', async () => {
  const onChange = vi.fn();
  await act(async () =>
    root.render(
      <QuestionMediaEditor
        answer
        edit={edit({ answer_code: { text: 'print(1)', language: 'python' } })}
        disabled={false}
        onChange={onChange}
      />
    )
  );
  expect(container.querySelector('textarea')!.value).toBe('print(1)');
  expect(container.textContent).toContain('Answer code');
  await act(async () => button('Remove answer code')!.click());
  expect(onChange).toHaveBeenCalledWith({
    answer_code: { text: '', language: '' },
  });
});

it('graders see answer code as a code block and answer pictures', async () => {
  await act(async () =>
    root.render(
      <>
        <QuestionCode code={{ text: 'x = 1', language: 'python' }} />
        <QuestionPictures
          images={[{ src: 'assets/a.png', alt: 'Parabola' }]}
          sized={false}
        />
      </>
    )
  );
  expect(container.querySelector('code')?.textContent).toContain('x = 1');
  expect(container.querySelector('img')?.getAttribute('alt')).toBe('Parabola');
});

it('a question picture can be marked as one students draw on; an answer picture cannot', async () => {
  const onChange = vi.fn();
  const axes = { src: 'assets/axes.png', alt: 'Axes', width: 60, draw: false };
  await act(async () =>
    root.render(
      <QuestionMediaEditor
        edit={edit({ images: [axes] })}
        disabled={false}
        onChange={onChange}
      />
    )
  );
  const box = container.querySelector('[role="checkbox"]') as HTMLElement;
  expect(box.getAttribute('aria-checked')).toBe('false');
  expect(container.textContent).toContain('Students draw on this');
  await act(async () => box.click());
  expect(onChange).toHaveBeenCalledWith({ images: [{ ...axes, draw: true }] });

  await act(async () =>
    root.render(
      <QuestionMediaEditor
        answer
        edit={edit({ answer_images: [axes] })}
        disabled={false}
        onChange={onChange}
      />
    )
  );
  expect(container.querySelector('[role="checkbox"]')).toBeNull();
  expect(container.textContent).not.toContain('Students draw on this');
});
