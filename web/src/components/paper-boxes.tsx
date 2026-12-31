/**
 * Mark answers: show where one student's answers are when the printed boxes do
 * not, because the student wrote on their own paper or outside a box. A large
 * window opens from the Grade page with the student's pages and the questions;
 * saving returns to grading. Only this paper changes.
 */
import { lazy, Suspense, useState } from 'react';
import { Dialog } from '@base-ui/react/dialog';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { SquareDashedMousePointer, XIcon } from 'lucide-react';
import { cn } from 'cn';
import {
  paperBoxesQuery,
  paperPdfUrl,
  savePaperBoxes,
  type PaperBoxes,
  type PaperBoxesUpdate,
} from '@/api/paper-boxes';
import {
  NAME,
  STUDENT_ID,
  clampBox,
  fromRegion,
  ownerBoxes,
  setOwnerBoxes,
  toRegion,
  type Draft,
  type Owner,
} from '@/lib/outline-draft';
import { usePortalContainer } from '@/lib/portal-container';
import { questionNumber } from '@/lib/question-number';
import { ErrorAlert } from './error-alert';
import { PaneLoading } from './loading';
import type { BoxSelection } from './outline-template';
import { Alert, AlertDescription, AlertTitle } from './ui/alert';
import { Button } from './ui/button';

// The page viewer brings the PDF reader with it, which is large, so it is
// loaded when this dialog is first opened and not with the Grade page.
const OutlineTemplate = lazy(async () => ({
  default: (await import('./outline-template')).OutlineTemplate,
}));

type Paper = {
  assignmentId: string;
  submissionId: number;
  /** The question open on the Grade page, chosen when the window opens. */
  questionId?: string;
};

/** What the window edits. Questions are keyed by their id. */
type Edited = { draft: Draft; ownPaper: boolean; noName: boolean };

function edited(boxes: PaperBoxes): Edited {
  return {
    ownPaper: boxes.own_paper,
    noName: boxes.no_name,
    draft: {
      questions: boxes.questions.map((question) => ({
        key: question.question_id,
        id: question.question_id,
        title: '',
        points: 0,
        boxes: question.boxes.map(fromRegion),
        parts: [],
      })),
      name: boxes.name_box ? fromRegion(boxes.name_box) : null,
      studentId: boxes.id_box ? fromRegion(boxes.id_box) : null,
    },
  };
}

function updateOf(
  { draft, ownPaper, noName }: Edited,
  revision: string
): PaperBoxesUpdate {
  return {
    revision,
    own_paper: ownPaper,
    no_name: noName && !draft.name,
    name_box: draft.name ? toRegion(draft.name) : null,
    id_box: draft.studentId ? toRegion(draft.studentId) : null,
    questions: draft.questions
      .filter((question) => question.boxes.length > 0)
      .map((question) => ({
        question_id: question.key,
        boxes: question.boxes.map(toRegion),
      })),
  };
}

/** Saves, then loads everything about the assignment again: pictures, grades
 * to check and lists all follow the boxes. */
function useSave({ assignmentId, submissionId }: Paper) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async (update: (boxes: PaperBoxes) => PaperBoxesUpdate) =>
      savePaperBoxes(
        assignmentId,
        submissionId,
        update(
          await client.ensureQueryData(
            paperBoxesQuery(assignmentId, submissionId)
          )
        )
      ),
    onSettled: () =>
      client.invalidateQueries({ queryKey: ['assignments', assignmentId] }),
  });
}

/** The button on the Grade page, always there. */
export function MarkAnswers(paper: Paper) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button
        variant="outline"
        title="Show where the answers are on this paper, when the printed boxes do not"
        onClick={() => setOpen(true)}
      >
        <SquareDashedMousePointer aria-hidden="true" />
        Mark answers
      </Button>
      <PaperBoxesDialog {...paper} open={open} onOpenChange={setOpen} />
    </>
  );
}

/** Shown over a paper that does not look like the printed assignment, until a
 * person says what it is. */
export function OwnPaperNotice(paper: Paper) {
  const [open, setOpen] = useState(false);
  const save = useSave(paper);
  return (
    <Alert className="mb-4 border-credit-partial/60 bg-credit-partial/10">
      <SquareDashedMousePointer aria-hidden="true" />
      <AlertTitle>Own paper?</AlertTitle>
      <AlertDescription>
        This does not look like the printed assignment, so every question shows
        the whole pages.
      </AlertDescription>
      <div className="col-start-2 mt-2 flex flex-wrap gap-2">
        <Button disabled={save.isPending} onClick={() => setOpen(true)}>
          Mark the answers
        </Button>
        <Button
          variant="outline"
          disabled={save.isPending}
          onClick={() =>
            save.mutate((boxes) => ({
              ...updateOf(edited(boxes), boxes.revision),
              own_paper: true,
            }))
          }
        >
          Show whole pages
        </Button>
        <Button
          variant="outline"
          disabled={save.isPending}
          onClick={() =>
            save.mutate((boxes) => ({
              revision: boxes.revision,
              own_paper: false,
              no_name: false,
              name_box: null,
              id_box: null,
              questions: [],
            }))
          }
        >
          It is the printed assignment
        </Button>
      </div>
      {save.error && (
        <ErrorAlert className="col-start-2 mt-2" error={save.error} />
      )}
      <PaperBoxesDialog {...paper} open={open} onOpenChange={setOpen} />
    </Alert>
  );
}

function PaperBoxesDialog({
  open,
  onOpenChange,
  ...paper
}: Paper & { open: boolean; onOpenChange: (open: boolean) => void }) {
  // Set by the editor: closing then asks before drawn boxes are lost.
  const [changed, setChanged] = useState(false);
  const [asking, setAsking] = useState(false);
  function close() {
    setChanged(false);
    setAsking(false);
    onOpenChange(false);
  }
  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        if (next) onOpenChange(true);
        else if (changed) setAsking(true);
        else close();
      }}
    >
      <Dialog.Portal container={usePortalContainer()}>
        <Dialog.Backdrop className="fixed inset-0 z-50 bg-black/40" />
        <Dialog.Popup className="fixed inset-2 z-50 flex flex-col bg-background text-sm text-foreground shadow-lg outline-none sm:inset-6">
          <div className="flex min-h-14 items-center gap-3 border-b px-4">
            <div className="min-w-0 flex-1 py-2">
              <Dialog.Title className="font-medium">Mark answers</Dialog.Title>
              <Dialog.Description className="text-xs text-muted-foreground">
                Choose a question, then drag a box around its answer. Drag more
                boxes if it continues elsewhere. Only this paper changes.
              </Dialog.Description>
            </div>
            <Dialog.Close
              render={<Button variant="ghost" size="icon" aria-label="Close" />}
            >
              <XIcon aria-hidden="true" />
            </Dialog.Close>
          </div>
          <PaperBoxesEditor
            {...paper}
            asking={asking}
            onKeepEditing={() => setAsking(false)}
            onChanged={setChanged}
            onClose={close}
          />
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function PaperBoxesEditor({
  asking,
  onKeepEditing,
  onChanged,
  onClose,
  ...paper
}: Paper & {
  /** Whether to ask about losing the changes. */
  asking: boolean;
  onKeepEditing: () => void;
  onChanged: (changed: boolean) => void;
  onClose: () => void;
}) {
  const { data, error } = useQuery({
    ...paperBoxesQuery(paper.assignmentId, paper.submissionId),
    // Always the newest state when the window opens, but never while drawing.
    refetchOnMount: 'always',
    refetchOnWindowFocus: false,
    gcTime: 0,
  });
  if (error) return <ErrorAlert className="m-4" error={error} />;
  if (!data) return <PaneLoading label="Opening paper…" />;
  return (
    <LoadedEditor
      // A paper that changed elsewhere starts again from what is stored.
      key={data.revision}
      {...paper}
      boxes={data}
      asking={asking}
      onKeepEditing={onKeepEditing}
      onChanged={onChanged}
      onClose={onClose}
    />
  );
}

function LoadedEditor({
  boxes,
  asking,
  onKeepEditing,
  onChanged,
  onClose,
  ...paper
}: Paper & {
  boxes: PaperBoxes;
  asking: boolean;
  onKeepEditing: () => void;
  onChanged: (changed: boolean) => void;
  onClose: () => void;
}) {
  const [state, setState] = useState(() => edited(boxes));
  const { draft, ownPaper, noName } = state;
  const [active, setActive] = useState<Owner>(
    () =>
      boxes.questions.find((q) => q.question_id === paper.questionId)
        ?.question_id ??
      boxes.questions[0]?.question_id ??
      NAME
  );
  const [selected, setSelected] = useState<BoxSelection | null>(null);
  const [focus, setFocus] = useState<{ owner: Owner; nonce: number } | null>(
    null
  );
  const save = useSave(paper);

  function change(next: Edited) {
    setState(next);
    onChanged(true);
  }
  function place(owner: Owner, list: ReturnType<typeof ownerBoxes>) {
    change({ ...state, draft: setOwnerBoxes(draft, owner, list) });
  }
  function activate(owner: Owner) {
    setActive(owner);
    setSelected(null);
    setFocus({ owner, nonce: (focus?.nonce ?? 0) + 1 });
  }
  function select(selection: BoxSelection | null) {
    setSelected(selection);
    if (selection) setActive(selection.owner);
  }
  const undrawn = ownPaper ? 'Whole pages' : 'Printed box';
  const drawn = draft.questions.some((question) => question.boxes.length > 0);

  /** One line of the list: a question, or the name or ID. */
  const row = (owner: Owner, label: string, none: string) => {
    const count = ownerBoxes(draft, owner).length;
    return (
      <li key={owner} className="flex items-center gap-1">
        <button
          type="button"
          aria-pressed={active === owner}
          className={cn(
            'flex min-h-10 min-w-0 flex-1 items-center justify-between gap-3 border border-transparent px-3 text-left outline-none hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring',
            active === owner && 'border-primary/50 bg-primary/12'
          )}
          onClick={() => activate(owner)}
        >
          <span className="truncate font-medium">{label}</span>
          <span className="shrink-0 text-xs text-muted-foreground">
            {count === 0 ? none : count === 1 ? '1 box' : `${count} boxes`}
          </span>
        </button>
        {count > 0 && (
          <Button
            variant="ghost"
            size="icon"
            aria-label={`Remove the boxes of ${label}`}
            title="Remove its boxes"
            onClick={() => place(owner, [])}
          >
            <XIcon aria-hidden="true" />
          </Button>
        )}
      </li>
    );
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col md:flex-row">
      <div className="min-h-0 min-w-0 flex-1">
        <Suspense fallback={<PaneLoading label="Loading the paper…" />}>
          <OutlineTemplate
            url={paperPdfUrl(paper.assignmentId, paper.submissionId)}
            what="paper"
            labelOf={questionNumber}
            draft={draft}
            selected={selected}
            activeRow={active}
            interaction="draw"
            focus={focus}
            onSelect={select}
            onDraw={(box) => {
              const single = active === NAME || active === STUDENT_ID;
              place(
                active,
                single
                  ? [clampBox(box)]
                  : [...ownerBoxes(draft, active), clampBox(box)]
              );
            }}
            onChange={({ owner, index }, box) =>
              place(
                owner,
                ownerBoxes(draft, owner).map((old, at) =>
                  at === index ? box : old
                )
              )
            }
            onRemove={({ owner, index }) => {
              place(
                owner,
                ownerBoxes(draft, owner).filter((_, at) => at !== index)
              );
              setSelected(null);
            }}
            onLeave={() => setSelected(null)}
          />
        </Suspense>
      </div>
      <div className="flex max-h-[45%] min-h-0 flex-col border-t md:max-h-none md:w-80 md:border-t-0 md:border-l">
        <div className="custom-scrollbar grid min-h-0 flex-1 content-start gap-5 overflow-y-auto p-4">
          <section className="grid gap-2">
            <h3 className="font-medium">Questions</h3>
            <ul className="grid gap-1">
              {draft.questions.map(({ key }) =>
                row(key, `Question ${questionNumber(key)}`, undrawn)
              )}
            </ul>
          </section>
          <fieldset className="grid gap-2">
            <legend className="mb-2 font-medium">
              Questions without a box show
            </legend>
            {[
              { own: true, label: 'The whole pages' },
              { own: false, label: 'The printed box of the assignment' },
            ].map(({ own, label }) => (
              <label key={label} className="flex min-h-6 items-center gap-2">
                <input
                  type="radio"
                  name="undrawn"
                  className="size-4 accent-primary"
                  checked={ownPaper === own}
                  onChange={() => change({ ...state, ownPaper: own })}
                />
                {label}
              </label>
            ))}
          </fieldset>
          <section className="grid gap-2">
            <h3 className="font-medium">Name</h3>
            <p className="text-xs text-muted-foreground">
              {drawn && !draft.name && !noName
                ? 'AI gets no pictures of the marked answers until you mark the name or say there is none.'
                : 'Marked names are kept away from AI. Whole pages are never sent to AI.'}
            </p>
            <ul className="grid gap-1">
              {row(NAME, 'Name', 'Not marked')}
              {row(STUDENT_ID, 'Student ID', 'Not marked')}
            </ul>
            <label className="flex min-h-6 items-center gap-2">
              <input
                type="checkbox"
                className="size-4 accent-primary"
                checked={noName && !draft.name}
                disabled={draft.name !== null}
                onChange={(event) =>
                  change({ ...state, noName: event.target.checked })
                }
              />
              There is no name on these pages
            </label>
          </section>
        </div>
        <div className="grid gap-2 border-t p-4">
          {save.error && <ErrorAlert error={save.error} />}
          {asking ? (
            <div role="alert" className="grid gap-2">
              <p>Close without saving your changes?</p>
              <div className="flex gap-2">
                <Button variant="destructive" onClick={onClose}>
                  Discard changes
                </Button>
                <Button variant="outline" onClick={onKeepEditing}>
                  Keep editing
                </Button>
              </div>
            </div>
          ) : (
            <Button
              disabled={save.isPending}
              onClick={() =>
                save.mutate(() => updateOf(state, boxes.revision), {
                  onSuccess: onClose,
                })
              }
            >
              {save.isPending ? 'Saving…' : 'Save and return to grading'}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
