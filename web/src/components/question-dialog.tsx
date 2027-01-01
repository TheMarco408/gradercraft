/**
 * Asks a question on the page and waits for the answer. It takes the place of
 * `window.confirm`, which the desktop app replaces with one that answers later:
 * code that asks with it goes on as if the person had agreed.
 */
import { useEffect, useRef, useState, type ReactNode } from 'react';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from './ui/alert-dialog';

/** One button of a question, and what choosing it answers. */
type Choice<T extends string> = {
  answer: T;
  label: string;
  /** `default` for the safe choice, `warning` for one that loses something. */
  variant?: 'default' | 'outline' | 'warning';
};

type Question = {
  title: string;
  detail?: ReactNode;
  /** The button that changes nothing; Escape chooses it too. */
  stay: string;
  /** `outline` when another choice is the suggested one. */
  stayVariant?: 'default' | 'outline';
  choices: Choice<string>[];
};

/**
 * `ask` shows a question and resolves to the chosen answer, or to null when the
 * person stays, presses Escape or leaves the page. Draw `dialog` somewhere on
 * the page.
 */
export function useQuestion(): {
  ask: <T extends string>(
    question: Omit<Question, 'choices'> & { choices: Choice<T>[] }
  ) => Promise<T | null>;
  dialog: ReactNode;
} {
  // Kept after the answer, so the text does not vanish while the box fades out.
  const [question, setQuestion] = useState<Question>();
  const [open, setOpen] = useState(false);
  const waiting = useRef<(answer: string | null) => void>(undefined);

  function answer(value: string | null) {
    waiting.current?.(value);
    waiting.current = undefined;
    setOpen(false);
  }

  // Nobody can answer once the page is gone, so nothing may go ahead.
  useEffect(
    () => () => {
      waiting.current?.(null);
      waiting.current = undefined;
    },
    []
  );

  return {
    ask: <T extends string>(
      next: Omit<Question, 'choices'> & { choices: Choice<T>[] }
    ) => {
      // A second question replaces the first, which changes nothing.
      waiting.current?.(null);
      setQuestion(next);
      setOpen(true);
      return new Promise<T | null>((resolve) => {
        waiting.current = (value) => resolve(value as T | null);
      });
    },
    dialog: question && (
      <AlertDialog
        open={open}
        onOpenChange={(next) => {
          if (!next) answer(null);
        }}
      >
        <AlertDialogContent className="data-[size=default]:sm:max-w-md">
          <AlertDialogHeader>
            <AlertDialogTitle>{question.title}</AlertDialogTitle>
            {question.detail && (
              <AlertDialogDescription>{question.detail}</AlertDialogDescription>
            )}
          </AlertDialogHeader>
          <AlertDialogFooter className="sm:flex-wrap">
            <AlertDialogAction
              type="button"
              variant={question.stayVariant ?? 'default'}
              onClick={() => answer(null)}
            >
              {question.stay}
            </AlertDialogAction>
            {question.choices.map((choice) => (
              <AlertDialogAction
                key={choice.answer}
                type="button"
                variant={choice.variant ?? 'warning'}
                onClick={() => answer(choice.answer)}
              >
                {choice.label}
              </AlertDialogAction>
            ))}
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    ),
  };
}
