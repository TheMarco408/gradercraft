/**
 * The answer key as a clean page to read and print: the title and date, then
 * each question with its points, answer and rubric, and the total. The
 * editor's Preview shows it, and a person who may not change the key (a
 * grader) reads it as their Answers & rubric page.
 */
import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import { Check } from 'lucide-react';
import type { components } from '@/api/schema';
import type { QAPreview } from '@/api/queries';
import { partLetter } from '@/lib/assignment-outline';
import { questionTotal, versionTotal } from '@/lib/points-balance';
import { GradingText } from './grading-text';
import { QuestionCode, QuestionPictures } from './question-pictures';

type Question = components['schemas']['QAQuestion'];
type Part = components['schemas']['QASubquestion'];
type RubricItem = NonNullable<Question['rubric']>[number];

/** "1 point", "2.5 points". */
const pointsText = (points: number) =>
  `${points} ${points === 1 ? 'point' : 'points'}`;

/** A rubric value with its sign, using a real minus sign: "+1", "−2", "0". */
const signed = (value: number) =>
  value > 0 ? `+${value}` : value < 0 ? `−${-value}` : '0';

/** The questions of one version; an assignment without versions has one list. */
export function versionQuestions(
  document: QAPreview['document'],
  version: string
): Question[] {
  return document.versions?.length
    ? (document.version_questions?.[version] ?? [])
    : document.questions;
}

/** Rubric items as a list; a group of criteria shows its name as a heading. */
function Rubric({ items }: { items: RubricItem[] }) {
  return (
    <ul className="space-y-1">
      {items.map((item, index) => {
        const criteria = item.subitems ?? [];
        if (item.group)
          return (
            <li key={index} className="pt-1">
              <p className="font-medium">
                {item.label}
                {item.pick_one && (
                  <span className="ms-2 font-normal text-muted-foreground">
                    pick one
                  </span>
                )}
              </p>
              <div className="ps-4">
                <Rubric items={criteria} />
              </div>
            </li>
          );
        return (
          <li key={index}>
            <div className="flex items-baseline justify-between gap-4">
              <span className="min-w-0 wrap-anywhere">{item.label}</span>
              {/* An item split into criteria has no value of its own. */}
              {!criteria.length && item.points_delta != null && (
                <span className="shrink-0 tabular-nums">
                  {signed(item.points_delta)}
                </span>
              )}
            </div>
            {/* Graders see a comment only on an item they can choose. */}
            {!criteria.length && item.default_comment && (
              // Formatted as on the Grade page, at the rubric's own size.
              <div className="text-muted-foreground [&>div]:text-sm">
                <GradingText>{item.default_comment}</GradingText>
              </div>
            )}
            {item.notes?.map((note, at) => (
              <p
                key={at}
                className="wrap-anywhere whitespace-pre-wrap text-muted-foreground"
              >
                {note}
              </p>
            ))}
            {!!criteria.length && (
              <div className="ps-4">
                <Rubric items={criteria} />
              </div>
            )}
          </li>
        );
      })}
    </ul>
  );
}

/** A question's (or part's) text, choices, answer and rubric. */
function Body({ question }: { question: Question | Part }) {
  const choices = question.choices ?? [];
  const correct = question.correct_choice_labels?.length
    ? question.correct_choice_labels
    : question.correct_choice_label
      ? [question.correct_choice_label]
      : [];
  const answers = (question.answers ?? []).filter((answer) => answer.trim());
  const hasAnswer =
    !!answers.length ||
    !!question.answer_images?.length ||
    !!question.answer_code?.text.trim();
  return (
    <div className="space-y-3">
      {question.prompt && <GradingText>{question.prompt}</GradingText>}
      <QuestionCode code={question.code} />
      <QuestionPictures images={question.images ?? []} sized={false} eager />
      {choices.length ? (
        <ul className="space-y-1" aria-label="Choices">
          {choices.map((choice) => {
            const right = correct.includes(choice.label);
            return (
              <li
                key={choice.label}
                className={`flex items-baseline gap-3 rounded-md px-3 py-1 ${right ? 'gc-key-answer bg-muted font-medium' : ''}`}
              >
                <span className="w-4 shrink-0">{choice.label}</span>
                <div className="min-w-0 flex-1">
                  <GradingText>{choice.text}</GradingText>
                </div>
                {right && (
                  <span className="flex shrink-0 items-center gap-1 text-sm">
                    <Check className="size-4" aria-hidden="true" />
                    Correct
                  </span>
                )}
              </li>
            );
          })}
          {!correct.length && (
            <li className="px-3 py-1 text-muted-foreground italic">
              No correct choice yet
            </li>
          )}
        </ul>
      ) : (
        <div className="gc-key-answer space-y-2 rounded-md border-s-4 border-primary bg-muted px-4 py-3">
          <p className="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
            Answer
          </p>
          {hasAnswer ? (
            <>
              {answers.map((answer, index) => (
                <div key={index}>
                  {index > 0 && (
                    <p className="text-sm text-muted-foreground">or</p>
                  )}
                  <GradingText>{answer}</GradingText>
                </div>
              ))}
              <QuestionCode code={question.answer_code} />
              <QuestionPictures
                images={question.answer_images ?? []}
                sized={false}
                eager
              />
            </>
          ) : (
            <p className="text-muted-foreground italic">No answer written</p>
          )}
        </div>
      )}
      {question.rubric?.length ? (
        <div className="max-w-xl text-sm leading-relaxed">
          <p className="mb-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase">
            Rubric
          </p>
          <Rubric items={question.rubric} />
        </div>
      ) : (
        <p className="text-sm text-muted-foreground">
          No rubric: graded Correct or Incorrect.
        </p>
      )}
    </div>
  );
}

/** The sheet itself, used on screen and again, hidden, for printing. */
function Sheet({
  document,
  version,
}: {
  document: QAPreview['document'];
  version: string;
}) {
  const questions = versionQuestions(document, version);
  // A date the teacher chose not to print is left off here too.
  const date = document.show_date === false ? '' : document.date;
  const versioned = !!document.versions?.length;
  return (
    <article className="gc-key mx-auto w-full max-w-3xl space-y-8 text-base wrap-break-word">
      <header className="space-y-1 border-b-2 border-foreground pb-4">
        <h2 className="text-3xl font-semibold tracking-tight">
          {document.title || 'Untitled assignment'}
        </h2>
        {(date || versioned) && (
          <p className="text-muted-foreground">
            {[date, versioned ? `Version ${version}` : '']
              .filter(Boolean)
              .join(' · ')}
          </p>
        )}
      </header>
      <ol className="space-y-8">
        {questions.map((question, index) => {
          const parts = question.subquestions ?? [];
          return (
            <li key={question.id} className="space-y-3 border-b pb-8">
              <div
                className={
                  parts.length ? 'space-y-3' : 'gc-key-block space-y-3'
                }
              >
                <h3 className="flex items-baseline justify-between gap-4 text-lg font-semibold">
                  <span>Question {index + 1}</span>
                  <span className="text-sm font-normal text-muted-foreground tabular-nums">
                    {pointsText(questionTotal(question))}
                  </span>
                </h3>
                {parts.length ? (
                  <>
                    {question.prompt && (
                      <GradingText>{question.prompt}</GradingText>
                    )}
                    <QuestionCode code={question.code} />
                    <QuestionPictures
                      images={question.images ?? []}
                      sized={false}
                      eager
                    />
                  </>
                ) : (
                  <Body question={question} />
                )}
              </div>
              {parts.map((part, at) => (
                <section key={part.id} className="gc-key-block space-y-3 ps-4">
                  <h4 className="flex items-baseline justify-between gap-4 font-semibold">
                    <span>
                      {index + 1}
                      {partLetter(at)}
                    </span>
                    <span className="text-sm font-normal text-muted-foreground tabular-nums">
                      {pointsText(part.points)}
                    </span>
                  </h4>
                  <Body question={part} />
                </section>
              ))}
            </li>
          );
        })}
      </ol>
      {questions.length ? (
        <p className="text-end text-lg font-semibold">
          Total: {pointsText(versionTotal(questions))}
        </p>
      ) : (
        <p className="text-muted-foreground">No questions yet.</p>
      )}
    </article>
  );
}

/**
 * The answer key of one version. It also keeps a copy outside the app's
 * layout that only the printer sees, so printing gives the whole key on white
 * paper, not the visible part of a scrolling window.
 */
export function AnswerKeySheet({
  document: keyDocument,
  version,
}: {
  document: QAPreview['document'];
  version: string;
}) {
  // Added after the first draw and removed when the page is put away, so a
  // page kept alive in the background never prints instead of the shown one.
  const [printing, setPrinting] = useState(false);
  useEffect(() => {
    // oxlint-disable-next-line react/set-state-in-effect -- see above
    setPrinting(true);
    return () => setPrinting(false);
  }, []);
  return (
    <>
      <Sheet document={keyDocument} version={version} />
      {printing &&
        createPortal(
          <div className="gc-print-root" aria-hidden="true">
            <Sheet document={keyDocument} version={version} />
          </div>,
          window.document.body
        )}
    </>
  );
}
