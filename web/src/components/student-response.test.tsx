// @vitest-environment happy-dom
/**
 * The switch between the answer and the full paper on the Grade page, the
 * paper's pages, and above all what anonymous grading keeps hidden on them.
 */
import { act, useState, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest';
import type { Answer, Question } from '@/api/queries';
import type { PaperPlaces } from '@/api/paper-boxes';
import { setPreference, usePreferences } from '@/stores/preferences';
import { AnswerView } from './answer-view';

vi.mock('./regrade-request', () => ({ RegradeRequestBar: () => null }));
// A stand-in that holds typed text, as the real panel holds an unsaved grade.
vi.mock('./grade-panel', () => ({
  GradePanel: function Panel(): ReactNode {
    const [text, setText] = useState('');
    return (
      <>
        <button onClick={() => setText('typed')}>type</button>
        <output>{text}</output>
      </>
    );
  },
}));

// A PDF of three pages that remembers which of them were drawn.
const drawn = vi.hoisted(() => [] as number[]);
vi.mock('@/lib/pdfjs', () => ({
  getDocument: () => ({
    destroy: async () => undefined,
    promise: Promise.resolve({
      numPages: 3,
      getPage: async (page: number) => ({
        getViewport: ({ scale }: { scale: number }) => ({
          width: 600 * scale,
          height: 800 * scale,
        }),
        render: () => {
          drawn.push(page);
          return { promise: Promise.resolve(), cancel: () => undefined };
        },
      }),
    }),
  }),
}));

const known: PaperPlaces = {
  questions: [
    { question_id: 'q1', boxes: [{ page: 2, bbox: [0.1, 0.5, 0.8, 0.2] }] },
    { question_id: 'q2', boxes: [{ page: 3, bbox: [0.1, 0.1, 0.8, 0.2] }] },
    { question_id: 'q3', boxes: [] },
  ],
  identity: [{ page: 1, bbox: [0.6, 0.05, 0.3, 0.05] }],
  identity_known: true,
};

/** What the server answers for a paper's places; a test may replace it. */
let places: (submission: number) => Promise<Response>;
let requests: string[];
const json = (value: unknown, status = 200) =>
  new Response(JSON.stringify(value), {
    status,
    headers: { 'content-type': 'application/json' },
  });

let root: Root;
let container: HTMLDivElement;
let client: QueryClient;

/** Lets requests, the lazily loaded viewer and drawing finish. */
const settle = () =>
  act(async () => new Promise((done) => setTimeout(done, 30)));

/** An answer with a picture, unless told otherwise. */
const answerOf = (image: string | null) =>
  ({
    response_text: '',
    response_image_url: image,
    response_image_width: 300,
    response_image_height: 100,
  }) as unknown as Answer;

async function show({
  submission = 1,
  question = 'q1',
  answer = answerOf('/api/picture.png') as Answer | null,
} = {}) {
  await act(async () =>
    root.render(
      <QueryClientProvider client={client}>
        <AnswerView
          // As on the Grade page.
          key={submission}
          assignmentId="a"
          navigating={false}
          onNext={undefined}
          submissionId={submission}
          question={
            {
              id: question,
              prompt: 'What is 2 + 2?',
              possible_points: 2,
              expected_answers: ['4'],
              rubric: [],
            } as unknown as Question
          }
          answer={answer}
          header={null}
        />
      </QueryClientProvider>
    )
  );
  await settle();
}

const button = (name: string) =>
  [...container.querySelectorAll('button')].find(
    (item) => (item.getAttribute('aria-label') ?? item.textContent) === name
  )!;
async function click(name: string) {
  await act(async () => button(name).click());
  await settle();
}
async function press(key: string, target: Element = document.body) {
  await act(async () => {
    for (const type of ['keydown', 'keyup'])
      target.dispatchEvent(
        new KeyboardEvent(type, { key, bubbles: true, cancelable: true })
      );
  });
  await settle();
}
const pages = () => container.querySelectorAll('[data-page]').length;
const outlines = () =>
  [...container.querySelectorAll('[data-answer-box]')].map((item) =>
    item.closest('[data-page]')!.getAttribute('data-page')
  );
const covers = () => [
  ...container.querySelectorAll<HTMLElement>('[data-name-cover]'),
];
const region = () =>
  container.querySelector<HTMLElement>('[aria-label="Full paper"]')!;
const link = () =>
  [...container.querySelectorAll('a')].find((item) =>
    item.textContent!.startsWith('Open in new tab')
  );
const count = (part: string) =>
  requests.filter((path) => path.endsWith(part)).length;

// Loaded ahead, so the first test does not depend on how long that takes.
beforeAll(() => import('./full-paper'));
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  setPreference('gradingLayout', 'side');
  setPreference('gradingView', 'answer');
  setPreference('anonymousGrading', false);
  drawn.length = 0;
  requests = [];
  places = async () => json(known);
  vi.stubGlobal('fetch', async (input: Request | string | URL) => {
    const path = new URL(
      input instanceof Request ? input.url : String(input),
      'http://localhost'
    ).pathname;
    requests.push(path);
    const submission = Number(/submissions\/(\d+)\//.exec(path)?.[1]);
    return path.endsWith('/places')
      ? places(submission)
      : new Response(new ArrayBuffer(8));
  });
  // Every page counts as near the visible part, so it is drawn at once.
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      private seen: (entries: object[]) => void;
      constructor(seen: (entries: object[]) => void) {
        this.seen = seen;
      }
      observe() {
        this.seen([{ isIntersecting: true }]);
      }
      disconnect() {}
    }
  );
  // happy-dom has no layout: page N starts 1000 pixels after the one before,
  // and a box is as far down its page as its style says.
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      const page = this.closest<HTMLElement>('[data-page]');
      const top = page
        ? (Number(page.dataset.page) - 1) * 1000 +
          (this.hasAttribute('data-answer-box')
            ? parseFloat((this as HTMLElement).style.top) * 10
            : 0) -
          (region()?.scrollTop ?? 0)
        : 0;
      return { top, left: 0, width: 600, height: 800 } as DOMRect;
    }
  );
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});
afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  client.clear();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('switches with the buttons and with P, keeping the choice and the focus', async () => {
  await show();
  expect(button('Answer').getAttribute('aria-pressed')).toBe('true');
  // Nothing about the full paper is asked for before it is chosen.
  expect(requests).toEqual([]);

  const full = button('Full paper');
  full.focus();
  await click('Full paper');
  expect(full.getAttribute('aria-pressed')).toBe('true');
  expect(document.activeElement).toBe(full);
  expect(pages()).toBe(3);
  expect(container.querySelector('img')).toBeNull();
  expect(localStorage.getItem('gradercraft.grading-view')).toBe('paper');

  // Also while the switch has the focus.
  await press('p', full);
  expect(usePreferences.getState().gradingView).toBe('answer');
  expect(container.querySelector('img')).not.toBeNull();
  await press('p');
  expect(pages()).toBe(3);
  // The next student opens the same way.
  await show({ submission: 2 });
  expect(pages()).toBe(3);
});

it.each(['side', 'split'] as const)(
  'is there without a picture or an answer in the %s layout',
  async (layout) => {
    setPreference('gradingLayout', layout);
    await show({ answer: answerOf(null) });
    expect(container.textContent).toContain('Nothing to show');
    await click('Full paper');
    expect(pages()).toBe(3);
    await click('Answer');
    await show({ answer: null });
    expect(container.textContent).toContain('No response recorded');
    await click('Full paper');
    expect(pages()).toBe(3);
  }
);

it('keeps unsaved feedback when switching', async () => {
  await show();
  await click('type');
  await click('Full paper');
  await press('p');
  await press('p');
  expect(container.querySelector('output')!.textContent).toBe('typed');
});

it('opens at the question and outlines only its boxes', async () => {
  setPreference('gradingView', 'paper');
  await show();
  expect(outlines()).toEqual(['2']);
  // The box starts at 1500: page 2, halfway down.
  expect(region().scrollTop).toBe(1500);

  // Another question of this paper: the same pages, at its own place.
  const page = container.querySelector('[data-page="1"]');
  await show({ question: 'q2' });
  expect(outlines()).toEqual(['3']);
  expect(region().scrollTop).toBe(2100);
  expect(container.querySelector('[data-page="1"]')).toBe(page);
  expect(count('/submissions/1/pdf')).toBe(1);
  // The grading panel starts afresh for another question.
  expect(container.querySelector('output')!.textContent).toBe('');

  // A question without boxes opens at the top.
  await show({ question: 'q3' });
  expect(outlines()).toEqual([]);
  expect(region().scrollTop).toBe(0);

  await show({ submission: 2 });
  expect(count('/submissions/2/pdf')).toBe(1);
  expect(count('/submissions/2/places')).toBe(1);
});

it('zooms only the view that is showing', async () => {
  setPreference('gradingView', 'paper');
  await show();
  const percent = () =>
    [...container.querySelectorAll('button')].find((item) =>
      item.textContent!.endsWith('Fit')
    )!.textContent;
  // The pane is as wide as the page.
  expect(percent()).toBe('100% · Fit');
  await press('-');
  expect(percent()).toBe('90% · Fit');
  await click('Zoom in');
  expect(percent()).toBe('100% · Fit');
  await click('Zoom in');
  expect(percent()).toBe('110% · Fit');
  expect(button('Rotate image')).toBeUndefined();
  await click('Answer');
  expect(percent()).toBe('100% · Fit');
});

it('opens what is shown in a new tab', async () => {
  await show();
  expect(link()!.getAttribute('href')).toMatch(/picture\.png$/);
  await click('Full paper');
  expect(link()!.getAttribute('href')).toMatch(/submissions\/1\/pdf#page=2$/);
  await show({ question: 'q3' });
  expect(link()!.getAttribute('href')).toMatch(/submissions\/1\/pdf$/);
});

it('shows the pages without outlines when the places cannot be read', async () => {
  places = async () => json({ detail: 'no' }, 500);
  setPreference('gradingView', 'paper');
  await show();
  expect(pages()).toBe(3);
  expect(outlines()).toEqual([]);
  expect(container.textContent).not.toContain('Show the pages anyway');
});

/** A places answer that waits until it is told to arrive. */
function delayed() {
  let arrive!: (response: Response) => void;
  places = () => new Promise((done) => (arrive = done));
  return async (value: PaperPlaces) => {
    arrive(json(value));
    await settle();
  };
}

/** Whether pages exist and can be seen. */
const visible = () => pages() > 0 && !region().classList.contains('invisible');

it('anonymous: draws nothing before this paper’s places are known', async () => {
  setPreference('anonymousGrading', true);
  setPreference('gradingView', 'paper');
  await show();
  expect(covers()).toHaveLength(1);

  // The places of paper 1 are known; those of paper 2 are not yet.
  drawn.length = 0;
  const arrive = delayed();
  await show({ submission: 2 });
  expect(pages()).toBe(0);
  expect(container.querySelector('canvas')).toBeNull();
  expect(drawn).toEqual([]);
  await arrive({
    ...known,
    identity: [{ page: 3, bbox: [0.1, 0.9, 0.3, 0.05] }],
  });
  expect(visible()).toBe(true);
  const [cover, ...others] = covers();
  expect(others).toEqual([]);
  expect(cover.closest('[data-page]')!.getAttribute('data-page')).toBe('3');
  expect(parseFloat(cover.style.top)).toBeCloseTo(85);
  expect(parseFloat(cover.style.height)).toBeCloseTo(15);
});

it('anonymous: covers the top of a page over its full width, above outlines', async () => {
  setPreference('anonymousGrading', true);
  setPreference('gradingView', 'paper');
  await show();
  const [cover] = covers();
  expect(cover.textContent).toBe('Name hidden');
  expect(cover.style.left).toBe('0%');
  expect(cover.style.width).toBe('100%');
  expect(cover.style.top).toBe('0%');
  expect(parseFloat(cover.style.height)).toBeCloseTo(15);
  expect(cover.className).toContain('z-20');
  expect(container.querySelector('[data-answer-box]')!.className).toContain(
    'z-10'
  );
  // No way to the PDF, which has no covers.
  expect(link()).toBeUndefined();
  // Sizes are shares of the page, so zooming leaves them as they are.
  await press('-');
  expect(covers()[0].style.height).toBe(cover.style.height);
});

it('anonymous: hides the pages while changed boxes are read again', async () => {
  setPreference('anonymousGrading', true);
  setPreference('gradingView', 'paper');
  await show();
  region().scrollTop = 700;
  const arrive = delayed();
  await act(async () => {
    // As after boxes are saved in Mark answers.
    void client.invalidateQueries({ queryKey: ['assignments', 'a'] });
  });
  await settle();
  expect(visible()).toBe(false);
  await arrive({
    ...known,
    identity: [{ page: 2, bbox: [0.1, 0.1, 0.3, 0.1] }],
  });
  expect(visible()).toBe(true);
  expect(
    covers().map((item) =>
      item.closest('[data-page]')!.getAttribute('data-page')
    )
  ).toEqual(['2']);
  // The pages stayed where they were.
  expect(region().scrollTop).toBe(700);
  expect(count('/pdf')).toBe(1);
});

it('anonymous: does not trust places read before the view was closed', async () => {
  setPreference('anonymousGrading', true);
  setPreference('gradingView', 'paper');
  await show();
  await click('Answer');
  await act(async () =>
    client.invalidateQueries({ queryKey: ['assignments', 'a'] })
  );
  const arrive = delayed();
  // Every render from here on: no page may be visible, not for a moment.
  const seen: boolean[] = [];
  const observer = new MutationObserver(() => seen.push(visible()));
  observer.observe(container, {
    childList: true,
    subtree: true,
    attributes: true,
  });
  await click('Full paper');
  expect(seen.length).toBeGreaterThan(0);
  expect(seen).not.toContain(true);
  await arrive(known);
  observer.disconnect();
  expect(visible()).toBe(true);
});

it('anonymous: warns when the name’s place is unknown, for each paper', async () => {
  places = async () => json({ ...known, identity_known: false });
  setPreference('anonymousGrading', true);
  setPreference('gradingView', 'paper');
  await show();
  expect(pages()).toBe(0);
  expect(drawn).toEqual([]);
  expect(count('/pdf')).toBe(0);
  expect(container.textContent).toContain(
    'does not know where the name is on this paper'
  );

  await click('Show the pages anyway');
  expect(visible()).toBe(true);
  // What is known stays covered, and there is still no link.
  expect(covers()).toHaveLength(1);
  expect(link()).toBeUndefined();
  // A look at the answer does not ask again.
  await press('p');
  await press('p');
  expect(visible()).toBe(true);

  await show({ submission: 2 });
  expect(pages()).toBe(0);
  expect(button('Show the pages anyway')).toBeDefined();
  // Coming back asks again too: agreeing is not stored.
  await show({ submission: 1 });
  expect(pages()).toBe(0);
});

it('anonymous: warns when the places cannot be read', async () => {
  places = async () => json({ detail: 'no' }, 500);
  setPreference('anonymousGrading', true);
  setPreference('gradingView', 'paper');
  await show();
  expect(pages()).toBe(0);
  await click('Show the pages anyway');
  expect(visible()).toBe(true);
});

it('anonymous: covers pages already showing in the same render', async () => {
  setPreference('gradingView', 'paper');
  await show();
  expect(covers()).toEqual([]);
  expect(link()).toBeDefined();
  // No waiting in between: `act` returns after the one render it causes.
  act(() => setPreference('anonymousGrading', true));
  expect(covers()).toHaveLength(1);
  expect(link()).toBeUndefined();
  act(() => setPreference('anonymousGrading', false));
  expect(covers()).toEqual([]);
});

it('anonymous: takes the pages away when their places are not known yet', async () => {
  delayed();
  setPreference('gradingView', 'paper');
  await show();
  expect(pages()).toBe(3);
  act(() => setPreference('anonymousGrading', true));
  expect(pages()).toBe(0);
});
