import { useRef, useState } from 'react';
import { Link } from '@tanstack/react-router';
import { LoaderCircle, X } from 'lucide-react';
import {
  editAssignmentDraft,
  type AssignmentLayout,
  type LayoutBox,
  type QAPreview,
  type QuestionEdit,
} from '@/api/queries';
import { questionImageUrl, uploadQuestionImage } from '@/api/question-images';
import { errorMessage } from '@/lib/error-message';
import { DEFAULT_IMAGE_WIDTH, defaultImageAlt } from '@/lib/image-sizes';
import { questionDraft } from '@/lib/question-draft';
import { describeSpace, linesAfterDrag, clampLines } from '@/lib/answer-space';
import { AnswerSpaceField } from './answer-space-field';
import { useLayoutLock } from '@/lib/layout-lock';
import { Button } from './ui/button';
import { Input } from './ui/input';
import { Label } from './ui/label';
import { Textarea } from './ui/textarea';
import { Popover, PopoverContent } from './ui/popover';
import { RichTextEditor } from './rich-text-editor';

type Question = QAPreview['document']['questions'][number];
type Part = NonNullable<Question['subquestions']>[number];

type Target =
  | { kind: 'header'; name: string; element: HTMLElement }
  | {
      kind: 'question';
      id: string;
      name: string;
      element: HTMLElement;
      isPart: boolean;
    };

function findQuestion(
  preview: QAPreview,
  version: string,
  id: string
): Question | Part | undefined {
  const { questions, version_questions } = preview.document;
  const list = version_questions?.[version] ?? questions;
  for (const question of list) {
    if (question.id === id) return question;
    const part = question.subquestions?.find((item) => item.id === id);
    if (part) return part;
  }
  return undefined;
}

const percent = (value: number) => `${value * 100}%`;

function boxStyle(box: LayoutBox) {
  return {
    left: percent(box.x),
    top: percent(box.y),
    width: percent(box.width),
    height: percent(box.height),
  };
}

/**
 * Transparent hit areas over one page of the PDF preview. Clicking a
 * question (or part) opens its text for editing in place; clicking the
 * header opens the title, date, time limit and instructions.
 */
export function PreviewEditOverlay({
  page,
  layout,
  preview,
  version,
  source,
  styleId,
  onSourceChange,
}: {
  page: number;
  layout: AssignmentLayout;
  preview: QAPreview;
  version: string;
  source: string;
  styleId?: string | null;
  /** The changed assignment source after a save. */
  onSourceChange: (qaMarkdown: string) => void;
}) {
  const [target, setTarget] = useState<Target | null>(null);
  // A scanned paper's answer space stays as printed.
  const layoutLocked = !!useLayoutLock();
  const versionKey = preview.document.versions?.length ? version : '';
  // Dragging a writing space saves at once; nothing closes afterwards.
  const resize = useSaveEdit({
    source,
    preview,
    onClose: () => {},
    onSourceChange,
  });
  const hit =
    'absolute cursor-pointer bg-transparent outline-2 outline-offset-0 outline-transparent hover:bg-primary/5 hover:outline-primary/50 focus-visible:bg-primary/5 focus-visible:outline-ring';
  return (
    <>
      <div className="absolute inset-0">
        {layout.header.page === page && (
          <button
            type="button"
            aria-label="Edit header"
            title="Edit header"
            className={hit}
            style={boxStyle(layout.header)}
            onClick={(event) =>
              setTarget({
                kind: 'header',
                name: 'Header',
                element: event.currentTarget,
              })
            }
          />
        )}
        {layout.questions.map((question, index) => (
          <div key={question.id}>
            {question.box.page === page && (
              <button
                type="button"
                aria-label={`Edit question ${index + 1}`}
                title={`Edit question ${index + 1}`}
                className={hit}
                style={boxStyle(question.box)}
                onClick={(event) =>
                  setTarget({
                    kind: 'question',
                    id: question.id,
                    name: `Question ${index + 1}`,
                    element: event.currentTarget,
                    isPart: false,
                  })
                }
              />
            )}
            {question.parts.map(
              (part, partIndex) =>
                part.box.page === page && (
                  <button
                    key={part.id}
                    type="button"
                    aria-label={`Edit question ${index + 1} part ${String.fromCharCode(97 + partIndex)}`}
                    title={`Edit part ${String.fromCharCode(97 + partIndex)}`}
                    className={hit}
                    style={boxStyle(part.box)}
                    onClick={(event) =>
                      setTarget({
                        kind: 'question',
                        id: part.id,
                        name: `Question ${index + 1} part ${String.fromCharCode(97 + partIndex)}`,
                        element: event.currentTarget,
                        isPart: true,
                      })
                    }
                  />
                )
            )}
          </div>
        ))}
        {layout.questions.flatMap((question, index) =>
          [question, ...question.parts].map((item, itemIndex) =>
            item.space_box && item.space_box.page === page && !layoutLocked ? (
              <SpaceHandle
                key={`space-${item.id}`}
                box={item.space_box}
                lines={item.space_lines ?? 1}
                lineHeight={layout.line_height}
                label={
                  itemIndex === 0
                    ? `Question ${index + 1}`
                    : `Question ${index + 1} part ${String.fromCharCode(96 + itemIndex)}`
                }
                onResize={(lines) => {
                  const found = findQuestion(preview, versionKey, item.id);
                  if (!found) return;
                  void resize.save([
                    { ...questionDraft(found, versionKey), space: lines },
                  ]);
                }}
                busy={resize.saving}
              />
            ) : null
          )
        )}
        {resize.error && (
          <p
            role="alert"
            className="absolute inset-x-2 bottom-2 bg-background/95 p-2 text-sm text-destructive shadow"
          >
            {resize.error}
          </p>
        )}
      </div>
      <Popover
        open={!!target}
        onOpenChange={(open) => {
          if (!open) setTarget(null);
        }}
      >
        {target && (
          <PopoverContent
            anchor={target.element}
            side="right"
            align="start"
            // With no room beside the page, it lies over it rather than
            // being squeezed above or below.
            collisionAvoidance={{ side: 'shift', align: 'shift' }}
            className="w-[26rem]"
            aria-label={`Edit ${target.name}`}
          >
            {target.kind === 'header' ? (
              <HeaderPanel
                preview={preview}
                source={source}
                styleId={styleId}
                onClose={() => setTarget(null)}
                onSourceChange={onSourceChange}
              />
            ) : (
              <QuestionPanel
                key={target.id}
                name={target.name}
                question={findQuestion(
                  preview,
                  versionKey ? version : '',
                  target.id
                )}
                isPart={target.isPart}
                preview={preview}
                source={source}
                version={versionKey}
                onClose={() => setTarget(null)}
                onSourceChange={onSourceChange}
              />
            )}
          </PopoverContent>
        )}
      </Popover>
    </>
  );
}

/** Send one edit through the same route the visual editor uses. */
function useSaveEdit({
  source,
  preview,
  onClose,
  onSourceChange,
}: {
  source: string;
  preview: QAPreview;
  onClose: () => void;
  onSourceChange: (qaMarkdown: string) => void;
}) {
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  async function save(
    edits: QuestionEdit[],
    metadata: Partial<{
      title: string;
      instructions: string;
      date: string;
      time_limit: string;
    }> = {}
  ) {
    setSaving(true);
    setError('');
    try {
      const result = await editAssignmentDraft(
        source,
        edits,
        {
          title: preview.document.title ?? '',
          instructions: preview.document.instructions ?? '',
          ...metadata,
        },
        new AbortController().signal
      );
      if (result.validation_error) {
        setError(result.validation_error);
        return;
      }
      onSourceChange(result.qa_markdown);
      onClose();
    } catch (cause) {
      setError(errorMessage(cause, 'Could not save this change. Try again.'));
    } finally {
      setSaving(false);
    }
  }
  return { save, saving, error };
}

function PanelHeading({
  title,
  onClose,
}: {
  title: string;
  onClose: () => void;
}) {
  return (
    <div className="mb-2 flex items-center gap-2">
      <h3 className="me-auto font-medium">{title}</h3>
      <Button
        type="button"
        variant="ghost"
        size="icon"
        aria-label="Close"
        title="Close"
        onClick={onClose}
      >
        <X aria-hidden="true" />
      </Button>
    </div>
  );
}

function PanelActions({
  saving,
  error,
  disabled,
  onClose,
}: {
  saving: boolean;
  error: string;
  disabled?: boolean;
  onClose: () => void;
}) {
  return (
    <>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onClose}>
          Cancel
        </Button>
        <Button type="submit" disabled={saving || disabled}>
          {saving && (
            <LoaderCircle
              aria-hidden="true"
              className="motion-safe:animate-spin"
            />
          )}
          Save
        </Button>
      </div>
    </>
  );
}

function QuestionPanel({
  name,
  question,
  isPart,
  preview,
  source,
  version,
  onClose,
  onSourceChange,
}: {
  name: string;
  question?: Question | Part;
  isPart: boolean;
  preview: QAPreview;
  source: string;
  version: string;
  onClose: () => void;
  onSourceChange: (qaMarkdown: string) => void;
}) {
  const [prompt, setPrompt] = useState(question?.prompt ?? '');
  const [layout, setLayout] = useState<
    Pick<QuestionEdit, 'space' | 'new_page'>
  >({
    space: question?.space ?? 'auto',
    new_page: question?.new_page ?? false,
  });
  const [images, setImages] = useState(question?.images ?? []);
  const [uploading, setUploading] = useState(0);
  const [pictureError, setPictureError] = useState('');
  const fileInput = useRef<HTMLInputElement>(null);
  const { save, saving, error } = useSaveEdit({
    source,
    preview,
    onClose,
    onSourceChange,
  });

  async function addPictures(files: File[]) {
    setPictureError('');
    setUploading((count) => count + files.length);
    for (const file of files) {
      try {
        const uploaded = await uploadQuestionImage(file);
        setImages((current) => [
          ...current,
          {
            src: uploaded.src,
            alt: defaultImageAlt(file.name),
            width: DEFAULT_IMAGE_WIDTH,
            draw: false,
          },
        ]);
      } catch (cause) {
        setPictureError(
          errorMessage(cause, `Could not add ${file.name || 'the picture'}.`)
        );
      } finally {
        setUploading((count) => count - 1);
      }
    }
  }

  if (!question) {
    return (
      <>
        <PanelHeading title={name} onClose={onClose} />
        <p className="text-sm text-muted-foreground">
          This question is not in the current assignment. Update the PDF.
        </p>
      </>
    );
  }
  return (
    <form
      className="space-y-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (saving || uploading) return;
        void save([
          { ...questionDraft(question, version), prompt, images, ...layout },
        ]);
      }}
    >
      <PanelHeading title={`Edit ${name.toLowerCase()}`} onClose={onClose} />
      <RichTextEditor
        autoFocus
        label={`${name} text`}
        value={prompt}
        onChange={setPrompt}
        onCancel={onClose}
        onSubmit={() => {
          if (!saving && !uploading)
            void save([
              {
                ...questionDraft(question, version),
                prompt,
                images,
                ...layout,
              },
            ]);
        }}
        onAddPicture={() => fileInput.current?.click()}
        pictureBusy={uploading > 0}
      />
      <input
        ref={fileInput}
        type="file"
        accept="image/*"
        multiple
        hidden
        data-testid="picture-input"
        onChange={(event) => {
          const files = Array.from(event.target.files ?? []);
          event.target.value = '';
          void addPictures(files);
        }}
      />
      {!!images.length && (
        <ul aria-label="Pictures" className="space-y-1">
          {images.map((image, index) => (
            <li
              key={`${image.src}-${index}`}
              className="flex items-center gap-2 text-sm"
            >
              {questionImageUrl(image.src) && (
                <img
                  src={questionImageUrl(image.src)!}
                  alt=""
                  className="size-8 border object-cover"
                />
              )}
              <span className="me-auto min-w-0 truncate">
                {image.alt || `Picture ${index + 1}`}
              </span>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                aria-label={`Remove picture ${index + 1}`}
                onClick={() =>
                  setImages((current) => current.filter((_, i) => i !== index))
                }
              >
                Remove
              </Button>
            </li>
          ))}
        </ul>
      )}
      {pictureError && (
        <p role="alert" className="text-sm text-destructive">
          {pictureError}
        </p>
      )}
      {!question.choices?.length && (
        <AnswerSpaceField
          kind={
            isPart
              ? 'part'
              : 'subquestions' in question && question.subquestions?.length
                ? 'parent'
                : 'question'
          }
          space={layout.space}
          newPage={!!layout.new_page}
          disabled={saving}
          onChange={(change) =>
            setLayout((current) => ({ ...current, ...change }))
          }
        />
      )}
      <PanelActions
        saving={saving}
        error={error}
        disabled={uploading > 0}
        onClose={onClose}
      />
    </form>
  );
}

function HeaderPanel({
  preview,
  source,
  styleId,
  onClose,
  onSourceChange,
}: {
  preview: QAPreview;
  source: string;
  styleId?: string | null;
  onClose: () => void;
  onSourceChange: (qaMarkdown: string) => void;
}) {
  const document = preview.document;
  const [title, setTitle] = useState(document.title ?? '');
  const [date, setDate] = useState(document.date ?? '');
  const [timeLimit, setTimeLimit] = useState(document.time_limit ?? '');
  const [instructions, setInstructions] = useState(document.instructions ?? '');
  const { save, saving, error } = useSaveEdit({
    source,
    preview,
    onClose,
    onSourceChange,
  });
  return (
    <form
      className="space-y-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (saving) return;
        void save([], {
          title,
          instructions,
          date,
          time_limit: timeLimit,
        });
      }}
    >
      <PanelHeading title="Edit header" onClose={onClose} />
      <Label className="block space-y-1">
        <span>Title</span>
        <Input value={title} onChange={(e) => setTitle(e.target.value)} />
      </Label>
      <div className="grid grid-cols-2 gap-2">
        <Label className="block space-y-1">
          <span>Date</span>
          <Input value={date} onChange={(e) => setDate(e.target.value)} />
        </Label>
        <Label className="block space-y-1">
          <span>Time limit</span>
          <Input
            value={timeLimit}
            onChange={(e) => setTimeLimit(e.target.value)}
          />
        </Label>
      </div>
      <Label className="block space-y-1">
        <span>Instructions</span>
        <Textarea
          value={instructions}
          onChange={(e) => setInstructions(e.target.value)}
        />
      </Label>
      <p className="text-xs text-muted-foreground">
        {styleId ? (
          <Link
            to="/settings/styles/$styleId"
            params={{ styleId }}
            className="underline underline-offset-4"
          >
            Change the header layout
          </Link>
        ) : (
          'Headers are built in Course settings → Assignment styles.'
        )}
      </p>
      <PanelActions saving={saving} error={error} onClose={onClose} />
    </form>
  );
}

/**
 * A grip on the bottom edge of a writing space. Dragging it (or pressing the
 * up and down arrows, then Enter) sets the space in whole ruled lines; the
 * PDF is drawn again with the new size. Nothing else on the page
 * moves by hand: the generator still places every box.
 */
function SpaceHandle({
  box,
  lines,
  lineHeight,
  label,
  busy,
  onResize,
}: {
  box: LayoutBox;
  lines: number;
  lineHeight: number;
  label: string;
  busy: boolean;
  onResize: (lines: number) => void;
}) {
  const current = clampLines(lines);
  const [pending, setPending] = useState<number | null>(null);
  const drag = useRef<{ startY: number; pageHeight: number } | null>(null);
  const shown = pending ?? current;

  function finish(value: number | null) {
    setPending(null);
    drag.current = null;
    // A shared space (not a whole number of lines) is saved even at the same count.
    if (value !== null && (value !== current || lines !== current))
      onResize(value);
  }

  return (
    <>
      {pending !== null && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute border-t-2 border-dashed border-primary"
          style={{
            left: percent(box.x),
            width: percent(box.width),
            top: percent(box.y + pending * lineHeight),
          }}
        >
          <span className="absolute end-0 -top-6 bg-primary px-1.5 py-0.5 text-xs text-primary-foreground">
            {describeSpace(pending)}
          </span>
        </div>
      )}
      <div
        role="slider"
        tabIndex={0}
        aria-label={`${label} answer space`}
        aria-valuemin={1}
        aria-valuemax={60}
        aria-valuenow={shown}
        aria-valuetext={`${describeSpace(shown)}${pending !== null ? '. Press Enter to keep it.' : ''}`}
        aria-busy={busy}
        title="Drag to change the answer space"
        className="absolute z-10 flex h-3 -translate-y-1/2 cursor-ns-resize touch-none items-center justify-center outline-none focus-visible:ring-2 focus-visible:ring-ring"
        style={{
          left: percent(box.x),
          width: percent(box.width),
          top: percent(box.y + box.height),
        }}
        onPointerDown={(event) => {
          if (busy) return;
          const page =
            event.currentTarget.parentElement?.getBoundingClientRect();
          if (!page?.height) return;
          event.currentTarget.setPointerCapture?.(event.pointerId);
          drag.current = { startY: event.clientY, pageHeight: page.height };
          setPending(current);
        }}
        onPointerMove={(event) => {
          if (!drag.current) return;
          const dy =
            (event.clientY - drag.current.startY) / drag.current.pageHeight;
          setPending(linesAfterDrag(box.height, dy, lineHeight));
        }}
        onPointerUp={() => finish(drag.current ? pending : null)}
        onPointerCancel={() => {
          drag.current = null;
          setPending(null);
        }}
        onKeyDown={(event) => {
          if (busy) return;
          if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
            event.preventDefault();
            const step = event.key === 'ArrowDown' ? 1 : -1;
            // From the latest value, so quick presses all count.
            setPending((value) => clampLines((value ?? current) + step));
          } else if (event.key === 'Enter' && pending !== null) {
            event.preventDefault();
            finish(pending);
          } else if (event.key === 'Escape') {
            setPending(null);
          }
        }}
        onBlur={() => {
          if (!drag.current) setPending(null);
        }}
      >
        <span className="h-1 w-10 rounded-full bg-primary/40 hover:bg-primary" />
      </div>
    </>
  );
}
