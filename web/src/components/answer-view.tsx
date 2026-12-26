/**
 * One answer on the Grade page: the question, the expected answer, the
 * student's response and the grading panel. On a wide screen the grader
 * chooses between two layouts and can drag the borders between the parts; a
 * narrow one always has a single column.
 */
import { cn } from 'cn';
import {
  gradingPaneBounds,
  setPreference,
  usePreferences,
} from '@/stores/preferences';
import { workspaceUrl } from '@/api/client';
import type { CSSProperties, ReactNode, RefObject } from 'react';
import type { Answer, Question } from '@/api/queries';
import { GradingText } from './grading-text';
import { AnswerCrop } from './answer-crop';
import { GradePanel } from './grade-panel';
import { PaneDivider } from './pane-divider';
import { RegradeRequestBar } from './regrade-request';
import { QuestionCode, QuestionPictures } from './question-pictures';
import { readingLabel } from '@/lib/reading-label';

/** Says where a reading came from: a rough one, the assistant's, or a circled choice. */
function ReadingLabel({ answer }: { answer: Answer }) {
  const label = readingLabel(answer.response_source, answer.response_provider);
  return label && <span className="font-normal"> ({label})</span>;
}

/** A part of the split layout: a bordered card that scrolls by itself. */
const pane =
  'grade-pane lg:min-h-0 lg:overflow-y-auto lg:overscroll-contain lg:border lg:bg-card';
const padded = 'lg:px-4 lg:pt-2 lg:pb-4';

const heading =
  'flex min-h-11 items-center text-base leading-snug font-semibold';

// The grid's sizes as CSS variables. `fr` shares what the gaps leave, and
// `minmax` in the grid's classes keeps every part usable on a small window.
const columnSizes = (share: number) => ({
  '--pane-left': `${share}fr`,
  '--pane-right': `${100 - share}fr`,
});
const rowSizes = (share: number) => ({
  '--pane-top': `${share}fr`,
  '--pane-bottom': `${100 - share}fr`,
});
const sideSize = (width: number) => ({ '--pane-side': `${width}px` });

/**
 * `side` layout: question, expected answer and response scroll together, with
 * grading beside them. `split` layout: question and grading share the top
 * half, and the response has the bottom half.
 *
 * Both use the same elements in the same order, and only the classes differ:
 * switching must not remount the grading panel, which holds typed feedback
 * that is not saved yet, nor the picture with its zoom.
 */
export function AnswerView({
  assignmentId,
  navigating,
  onNext,
  submissionId,
  question,
  answer,
  header,
  advanceRef,
}: {
  assignmentId: string;
  navigating: boolean;
  onNext: (() => void) | undefined;
  submissionId: number;
  question: Question;
  answer: Answer | null;
  /** The question picker and its progress bar. */
  header: ReactNode;
  /** Filled with the grading panel's save-and-next; see `GradePanel`. */
  advanceRef?: RefObject<(() => void) | null>;
}) {
  const split = usePreferences((state) => state.gradingLayout === 'split');
  const splitColumn = usePreferences((state) => state.gradingSplitColumn);
  const splitRow = usePreferences((state) => state.gradingSplitRow);
  const sideWidth = usePreferences((state) => state.gradingSideWidth);
  const regrade = answer && (
    <RegradeRequestBar
      key={`${submissionId}-${question.id}`}
      assignmentId={assignmentId}
      submissionId={submissionId}
      questionId={question.id}
    />
  );
  const imageUrl = answer?.response_image_url;
  const responseHeading = (
    <h2 id="response-heading" className={cn(heading, 'shrink-0')}>
      Student response
    </h2>
  );
  // The bottom half is short: the picture's toolbar holds the heading there.
  const headingInToolbar = split && Boolean(imageUrl);
  return (
    <div
      style={
        {
          ...columnSizes(splitColumn),
          ...rowSizes(splitRow),
          ...sideSize(sideWidth),
        } as CSSProperties
      }
      className={cn(
        'grid gap-8 lg:relative lg:min-h-0 lg:flex-1',
        split
          ? 'lg:mb-3 lg:grid-cols-[minmax(min(20rem,48%),var(--pane-left))_minmax(min(20rem,48%),var(--pane-right))] lg:grid-rows-[minmax(8rem,var(--pane-top))_minmax(8rem,var(--pane-bottom))] lg:gap-3'
          : 'border-t pt-4 lg:grid-cols-[minmax(18rem,1fr)_minmax(20rem,var(--pane-side))] lg:grid-rows-[minmax(0,1fr)] lg:gap-0'
      )}
    >
      <div
        className={cn(
          'flex min-w-0 flex-col gap-4',
          split
            ? // Its two children become cells of the grid themselves.
              'lg:contents'
            : 'lg:-ms-2 lg:me-3 lg:-mt-2 lg:[scrollbar-gutter:stable] lg:overflow-y-auto lg:overscroll-contain lg:ps-2 lg:pe-3 lg:pt-2 lg:pb-4'
        )}
      >
        <div
          className={cn(
            'flex min-w-0 flex-col gap-4',
            split && [
              pane,
              padded,
              // Smaller pictures, so the expected answer stays near; a click
              // opens one in full.
              'lg:col-start-1 lg:row-start-1 lg:[&_figure_img]:max-h-44',
            ]
          )}
        >
          {split && header}
          <section aria-labelledby="question-heading">
            {/* The picker just above already says which question this is. */}
            <h2 id="question-heading" className={split ? 'sr-only' : heading}>
              Question
            </h2>
            <GradingText>{question.prompt}</GradingText>
            {!!question.images?.length && (
              <div className="mt-3">
                <QuestionPictures images={question.images} sized={false} />
              </div>
            )}
          </section>
          {['multiple_choice', 'multiple_answer'].includes(
            question.question_type
          ) &&
            !question.expected_answers.length && (
              <p className="text-muted-foreground">
                This question has no correct choice yet, so its answers are not
                scored for you. Choose one on Answers & rubric.
              </p>
            )}
          {(question.expected_answers.length > 0 ||
            !!question.answer_images?.length ||
            !!question.answer_code?.text.trim()) && (
            <section aria-labelledby="expected-heading">
              <h2 id="expected-heading" className={heading}>
                Expected answer
              </h2>
              <div className="grid gap-3">
                {question.expected_answers.map((text, index) => (
                  <GradingText key={index}>{text}</GradingText>
                ))}
                <QuestionCode code={question.answer_code} />
                <QuestionPictures
                  images={question.answer_images ?? []}
                  sized={false}
                />
              </div>
            </section>
          )}
          {split && regrade}
        </div>
        <section
          aria-labelledby="response-heading"
          className={cn(
            'min-w-0',
            split && [
              pane,
              'lg:col-span-2 lg:row-start-2 lg:flex lg:flex-col',
              // The picture's toolbar and area reach the edges of the card.
              !imageUrl && padded,
            ]
          )}
        >
          {!headingInToolbar && responseHeading}
          {answer ? (
            <div className={cn(split && 'lg:flex lg:min-h-0 lg:flex-1')}>
              {answer.response_text && (
                <div
                  className={cn(
                    'mb-4',
                    // Beside the picture, so the picture keeps the height.
                    split && 'lg:mb-0 lg:min-w-0 lg:overflow-y-auto',
                    split &&
                      (imageUrl ? 'lg:w-1/3 lg:border-e lg:p-4' : 'lg:flex-1')
                  )}
                >
                  <h3 className="mb-1 text-sm leading-snug text-muted-foreground">
                    Transcription
                    <ReadingLabel answer={answer} />
                  </h3>
                  <GradingText>{answer.response_text}</GradingText>
                </div>
              )}
              {imageUrl ? (
                <div
                  className={cn(
                    split &&
                      'lg:flex lg:min-h-0 lg:min-w-0 lg:flex-1 lg:flex-col'
                  )}
                >
                  <AnswerCrop
                    key={imageUrl}
                    url={workspaceUrl(imageUrl)}
                    width={answer.response_image_width}
                    height={answer.response_image_height}
                    submissionId={submissionId}
                    questionId={question.id}
                    fill={split}
                    heading={headingInToolbar && responseHeading}
                  />
                </div>
              ) : (
                <p className="max-w-prose pt-4 pb-8 text-muted-foreground">
                  Nothing to show for this question. The outline had no box for
                  it when this submission was created. Use Mark answers above to
                  show where it is on this paper.
                </p>
              )}
            </div>
          ) : (
            <p className="max-w-prose py-8">
              No response recorded for this question.
            </p>
          )}
        </section>
      </div>
      <aside
        aria-label="Grading"
        className={cn(
          'flex min-w-0 flex-col border-t pt-6',
          split
            ? [pane, padded, 'lg:col-start-2 lg:row-start-1']
            : 'lg:min-h-0 lg:border-s lg:border-t-0 lg:ps-4 lg:pt-0'
        )}
      >
        <div
          className={cn(
            'flex flex-col',
            !split &&
              'lg:-me-4 lg:-mt-2 lg:min-h-0 lg:flex-1 lg:[scrollbar-gutter:stable] lg:overflow-y-auto lg:overscroll-contain lg:ps-2 lg:pe-4 lg:pt-2 lg:pb-4'
          )}
        >
          {!split && header && (
            <div className="mb-6 shrink-0 lg:sticky lg:top-0 lg:z-10 lg:mb-0 lg:bg-background lg:pb-6">
              {header}
            </div>
          )}
          {answer ? (
            <GradePanel
              assignmentId={assignmentId}
              question={question}
              answer={answer}
              navigating={navigating}
              onNext={onNext}
              regrade={split ? null : regrade}
              advanceRef={advanceRef}
            />
          ) : (
            <p className="text-muted-foreground">
              This question has no extracted response to grade. Check the
              submission scan.
            </p>
          )}
        </div>
      </aside>
      {/* Each line is placed in a cell of the grid, and hangs over its edge. */}
      {split ? (
        <>
          <PaneDivider
            key="column"
            label="Resize question and grading"
            orientation="vertical"
            unit="percent"
            value={splitColumn}
            bounds={gradingPaneBounds.gradingSplitColumn}
            variables={columnSizes}
            onChange={(value) => setPreference('gradingSplitColumn', value)}
            className="inset-y-0 -right-3 col-start-1 col-end-2 row-start-1 row-end-2 w-3"
          />
          <PaneDivider
            key="row"
            label="Resize student response"
            orientation="horizontal"
            unit="percent"
            value={splitRow}
            bounds={gradingPaneBounds.gradingSplitRow}
            variables={rowSizes}
            onChange={(value) => setPreference('gradingSplitRow', value)}
            className="inset-x-0 -bottom-3 col-start-1 col-end-3 row-start-1 row-end-2 h-3"
          />
        </>
      ) : (
        <PaneDivider
          key="side"
          label="Resize grading panel"
          orientation="vertical"
          unit="pixels"
          value={sideWidth}
          bounds={gradingPaneBounds.gradingSideWidth}
          variables={sideSize}
          onChange={(value) => setPreference('gradingSideWidth', value)}
          className="inset-y-0 -left-1.5 col-start-2 col-end-3 row-start-1 row-end-2 w-3"
        />
      )}
    </div>
  );
}
